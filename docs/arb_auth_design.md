# Platform Authentication Service Plan

Status: requirements and architecture reformulated; implementation pending.

## Decision

Authentication is a standalone platform service. It is not part of the
arbitrage domain and must not depend on arbitrage concepts, venue connectors,
market data, order models, or trading policy.

The service will be implemented in Rust. Other services may be written in
Rust, Go, Python, or another language, but they will consume a versioned API.
Protobuf is the default boundary when a consumer cannot use the native Rust
library or when a process/service boundary is required. It is not required for
internal Rust-only domain types where normal Rust APIs are clearer.

The service is responsible for:

- Authentication and identity lifecycle.
- Authorization decisions and policy evaluation.
- Credential, session, and token lifecycle.
- Security audit events and audit-query APIs.
- Provider integrations and security-related operational state.

Business services remain responsible for their own domain rules. They ask the
auth service whether a principal may perform an operation; they do not copy
password, token, SAML, or API-key logic into local code.

## Monorepo structure

The intended layout is:

```text
proto/auth/v1/                 Versioned cross-language API and event schemas.
rust/crates/platform_security Shared secret, crypto, redaction, and identity
                               primitives with no service or domain coupling.
rust/crates/auth_domain       Provider-neutral authentication and authorization
                               types and policy logic.
rust/crates/auth_proto        Rust code generated from proto/auth/v1.
rust/services/auth_service    Rust service binary, transport, storage, and
                               provider adapters.
```

The exact Bazel package names may follow the repository's existing conventions,
but the dependency direction must remain:

```text
platform_security -> auth_domain -> auth_service
                              \-> auth_proto / transport adapters
```

`platform_security` must not depend on HTTP, databases, SAML providers,
arbitrage, or Python. `auth_domain` must not own network clients or persistence.
The service composes those layers and is the only place that should coordinate
provider calls, storage, policy, and audit recording.

## Shared security dependencies

Security functionality is common monorepo infrastructure. External Rust
dependencies should be declared once in the workspace, pinned through the
existing lockfile, and exposed to Bazel through the same crate repository.
Individual services should consume workspace dependencies rather than adding
unreviewed duplicate versions.

The initial dependency policy should prefer maintained, specialist libraries:

- `argon2` for Argon2id password hashing.
- `secrecy` and `zeroize` for secret ownership and clearing behavior.
- RustCrypto `hmac`, `sha2`, and `base64` for approved signing and encoding
  primitives.
- `rustls` and `rustls-pemfile` for TLS and certificate material.
- `oauth2` and `openidconnect` for OAuth2/OIDC protocol flows and discovery.
- A maintained SAML implementation for SAML parsing and validation once the
  provider adapter is added.
- `prost` and `tonic` for protobuf generation and gRPC transport where gRPC is
  selected.

JWT parsing, JWT signature verification, SAML validation, and cryptographic
algorithms must not be handwritten. The shared security crate provides safe
wrappers, validated configuration, redaction, and common policy; it does not
replace specialist protocol libraries.

## Cross-language contract

The protobuf contract should define only stable service-level concepts:

- Login and authentication requests/results.
- SAML/OIDC provider configuration references and login callbacks.
- API-key creation, rotation, revocation, and validation results.
- Access-token issuance, refresh, revocation, and introspection.
- Principal, tenant, role, scope, permission, and authorization decision data.
- Security audit events and query filters.
- Health, readiness, capability, and protocol-version metadata.

Protobuf messages must never carry raw passwords, private keys, refresh tokens,
API-key secrets, or unrestricted credential material. Secrets are supplied to
the Rust service through a secret-provider interface and referred to by opaque
identifiers. Generated Go/Python bindings are compatibility clients, not
alternative implementations of the security model.

Use additive schema evolution, explicit enum defaults, reserved field numbers,
request IDs, idempotency keys for mutations, and a documented compatibility
policy. Rust consumers may use the generated types at the transport boundary
and convert into typed domain values immediately.

## Authentication requirements

### Usernames and passwords

- Store a normalized, tenant-scoped username and an Argon2id password verifier;
  never store plaintext or reversible passwords.
- Enforce a password policy without silently truncating input.
- Use constant-time verification and an indistinguishable invalid-credential
  response to reduce account enumeration.
- Apply login throttling, account lockout or progressive delay, and suspicious
  login detection outside the password hash itself.
- Support password change, reset, disable, and credential revocation as
  audited mutations.
- Require a second factor or step-up authentication for privileged actions when
  the configured policy requires it.

### SAML

SAML is a provider adapter, not a separate authorization system. The service
must support an SP-initiated login flow and an assertion consumer endpoint
through a maintained SAML library.

Validation must include signature and certificate trust, issuer, audience,
recipient, destination, timestamps, clock-skew limits, InResponseTo/replay
protection, and provider configuration. Attribute-to-user mapping, tenant
selection, group/role mapping, and just-in-time provisioning are explicit
policy decisions and are audited. Raw assertions and sensitive attributes must
not be written to ordinary logs.

### OAuth2/OIDC and Auth0

Auth0 is modelled as an OAuth2/OIDC provider, not as a special credential
class. Provider configuration includes issuer, discovery endpoint, audience,
scopes, client authentication method, and callback policy.

Support Authorization Code with PKCE for interactive user login, Device
Authorization where supported, and Client Credentials only for service-to-
service authentication. Validate issuer, audience, signature, nonce, `exp`,
`nbf`, and required scopes before creating a local principal or session.

An identity-provider login does not itself grant application permission. Local
tenant membership, role/scope mapping, account status, and authorization policy
must still pass.

### API keys

- Generate high-entropy random keys with a non-secret public prefix.
- Show the secret portion only once at creation or rotation.
- Store only a keyed or cryptographically strong digest, never the presented
  key; use a server-side pepper held by the secret provider where appropriate.
- Associate keys with a service or user principal, tenant, scopes, expiry,
  creation metadata, last-used metadata, and a rotation/revocation state.
- Support immediate revocation, scheduled expiry, rotation overlap, and
  last-used monitoring.
- Do not accept API keys in URLs unless a provider protocol makes it
  unavoidable; redact them from request, error, and audit output.

### Auth tokens and sessions

The first implementation should issue opaque access and refresh tokens. Store
only token digests and metadata, and expose introspection to services. This
avoids putting authorization claims into an application token before the
policy and key-rotation model is mature.

Later, short-lived signed JWT access tokens may be added for high-throughput
read paths. If so, signing keys require a key ID, rotation, publication through
JWKS, algorithm allowlisting, issuer/audience validation, and an emergency
revocation strategy. Services must not accept arbitrary self-signed tokens.

All token types need expiry, revocation, refresh-token rotation, reuse
detection, tenant binding, and audit events. Browser sessions need secure,
HttpOnly, same-site cookies and CSRF protection where a browser UI is added.

## Authorization

Authentication answers "who are you?" Authorization answers "may this
 principal perform this operation on this resource in this context?"

The service should provide deny-by-default policy evaluation with:

- Tenant and service principal isolation.
- Roles mapped to permissions and scopes.
- Resource and action checks for ABAC-style constraints where needed.
- Explicit allowlists and explicit denies for high-risk operations.
- Policy version in every decision and audit event.
- Optional step-up authentication and approval requirements.
- Fail-closed behavior when policy storage or required identity claims are
  unavailable.

Each decision should include an allow/deny result, stable reason code, policy
version, principal ID, tenant ID, resource/action, request ID, and expiry. It
must not include passwords, tokens, SAML assertions, or secret values.

Business services must use the decision API for authorization. They may cache
short-lived positive decisions only when the policy specifies a bounded TTL
and a revocation strategy.

## Security audit

Audit is a first-class service responsibility, not ordinary application
logging. Record authentication attempts, successful and failed logins,
password changes/resets, SAML/OIDC events, API-key lifecycle, token lifecycle,
authorization decisions for sensitive actions, policy changes, provider
configuration changes, administrative access, and security failures.

Each event should contain an event ID, timestamp, request/correlation ID,
principal/subject when known, tenant, service, action, outcome, reason code,
source address or trusted proxy metadata, provider, policy version, and a
secret-free metadata map.

The audit path should be append-only from the service perspective, durable,
access-controlled, queryable, and exportable to an immutable retention system.
Tamper evidence such as chained event digests or signed batches should be
considered for the durable implementation. Audit write failure must fail closed
for security-sensitive mutations unless an explicitly documented emergency
mode is enabled; emergency mode itself is audited and alerted.

## Secret and trust boundaries

- Secrets are loaded at runtime through a `SecretProvider` abstraction.
- Configuration contains references, not secret values.
- No secrets in Git, Bazel action arguments, protobuf messages, metrics labels,
  traces, panic messages, or ordinary logs.
- Separate development, test, paper, and production credential namespaces.
- Use least-privilege service identities and mTLS or equivalent authenticated
  service transport for internal callers.
- Protect admin operations with separate roles, step-up authentication, and
  approval where appropriate.
- Do not allow an LLM or arbitrary business service to retrieve raw secrets.
- Rotate password peppers, API-key material, token-signing keys, SAML
  certificates, and mTLS certificates with overlap and revocation procedures.

## Idempotency and consistency

All security mutations accept a caller-provided idempotency key scoped to the
authenticated principal and operation. Persist the request result before
returning it so retries return the original result instead of creating another
credential or token.

Important cases include API-key creation and rotation, password reset
completion, token refresh, revocation, SAML assertion consumption, role/policy
changes, and audit event ingestion.

SAML responses and refresh tokens require replay/reuse detection. Concurrent
refresh requests must be serialized or resolved deterministically. Revocation
must be visible within the documented consistency window, and authorization
decisions must declare whether they are strongly consistent or cacheable.

## Scaling and availability

The Rust service should be stateless at the HTTP/gRPC layer. Durable identity,
credential, policy, idempotency, and audit state belongs in an external
durable store. Development can use a local database; production must not use
process-local maps as the source of truth.

Scale read-heavy introspection and authorization independently from login and
administrative mutation paths. Add bounded caches only for public provider
metadata and explicitly cacheable decisions. Protect the service with rate
limits per IP, tenant, principal, provider, and credential. Apply backpressure
to audit and provider calls.

Readiness must verify required storage, secret-provider, key, and audit
dependencies. Health checks must not leak provider configuration or secret
status. Alerts should cover authentication failure spikes, brute-force signals,
token refresh failures, SAML certificate expiry, OIDC discovery/JWKS failures,
API-key anomalies, audit write failures, policy-store latency, revocation lag,
and unusual authorization denials.

## Implementation plan

1. Contract and threat model

   Finalize protobuf service/event schemas, principal and permission semantics,
   trust boundaries, threat model, retention policy, error taxonomy, and
   compatibility/versioning rules. Add API conformance fixtures.

2. Shared security crate

   Implement `platform_security` with secret references, redacted wrappers,
   Argon2id configuration, approved digest/signature interfaces, token metadata,
   secure ID generation, validation helpers, and security-safe error types.
   Add unit and property tests without network or live credentials.

3. Provider-neutral domain

   Implement `auth_domain` for principals, tenants, credentials, sessions,
   roles, scopes, permissions, authorization decisions, lifecycle states,
   idempotency records, and audit event models. Keep it independent of HTTP and
   persistence.

4. Service and persistence ports

   Implement `auth_service` with repository traits, secret-provider traits,
   audit sink, policy store, rate-limit port, and service configuration. Add a
   durable production repository adapter and a separate local/test adapter.

5. Authentication mechanisms

   Add password authentication and lifecycle first, followed by API keys and
   opaque tokens. Add OIDC/Auth0, then SAML through maintained protocol
   adapters. Every mechanism must have negative-path tests and audit coverage.

6. Transport and language bindings

   Generate Rust protobuf types and expose the versioned service over the
   selected transport. Generate Go/Python bindings only for consumers that
   cannot use Rust directly. Add compatibility tests against the protobuf
   fixtures and keep raw secrets out of every message.

7. Authorization and audit operations

   Add policy administration, decision APIs, append-only audit storage,
   audit-query access controls, tamper-evidence support, and operational
   metrics/alerts.

8. Production hardening

   Add key rotation drills, backup/restore, revocation-lag tests, load tests,
   dependency and supply-chain checks, fuzzing for protocol boundaries,
   disaster recovery, and deployment runbooks. Only after this stage should
   business services integrate privileged operations.

## Testing standard

Required coverage includes:

- Unit tests for normalization, password policy, Argon2id verification,
  constant-time comparisons, secret redaction, token expiry, and policy logic.
- Property tests for IDs, idempotency behavior, permission evaluation, and
  canonical security metadata.
- Protocol contract tests for SAML signature/issuer/audience/replay checks and
  OIDC issuer/audience/nonce/key-rotation behavior using local fixtures.
- API-key and token rotation, revocation, expiry, reuse, and concurrent-refresh
  tests.
- Authorization tests for tenant isolation, default deny, policy versioning,
  stale caches, step-up requirements, and service-principal boundaries.
- Audit tests proving security mutations emit complete, secret-free, durable
  events and that audit failure follows the configured fail-closed policy.
- HTTP/gRPC compatibility tests generated from protobuf fixtures.
- Load, rate-limit, timeout, dependency-outage, and recovery tests.
- Fuzzing for untrusted JSON, protobuf, SAML, JWT/OIDC, headers, and cookies.
- Static analysis, dependency advisories, secret scanning, and tests that
  contain no production credentials or external endpoints.

## Relationship to the arbitrage system

The arbitrage project will eventually use this service as one consumer. It
will request an authorization decision or a scoped token through the service
contract, and it may receive generated Rust/Python bindings when useful. It
must not contain the identity database, password verifier, SAML client, API-key
store, token-signing keys, or security audit implementation.

This separation allows the auth service to secure future personal projects
without making the security model depend on whether the current consumer is an
arbitrage researcher, data pipeline, notebook, or another service.
