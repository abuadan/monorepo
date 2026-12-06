---
name: rust-error-handling
description: Design and review Rust error types following Roman Kashitsyn's "Designing error types in Rust" (be empathetic to the caller). Use this whenever writing or changing Rust code that defines an error enum, returns Result, uses `?`, panic!/unwrap/expect, anyhow, thiserror, Box<dyn Error>, or validates input — and when reviewing Rust code or refactoring error handling, even if the user never says "error handling".
---

# Rust error handling

Source: Roman Kashitsyn, [Designing error types in Rust](https://mmapped.blog/posts/12-rust-error-handling) (2022).

The idea behind every rule here is **be empathetic to the caller**. Most bad error types come from making life easy for the person writing the function at the expense of the person calling it. Before you settle on an error type, picture handling it yourself. Could you write robust code using only the type and its docs? Could you turn each case into a message an end user can act on?

Treat these as goals rather than rigid rules. The closer the code gets to them, the better it is.

## Crate conventions come first

These rules apply to every Rust crate. If a crate or its workspace documents its own error conventions (a `conventions.md`, `CONTRIBUTING.md`, `CLAUDE.md` or a crate README), read them first. They take precedence wherever they are stricter or more specific, for example one enum per layer instead of per function, or no new dependencies without approval. Before using `thiserror` or `anyhow`, check whether the crate already depends on it. If it doesn't, adding it is a dependency change, so ask the user first.

## Libraries and applications

- **Library code** is called by other code. It should recover transparently where it can, and otherwise give the caller a complete, typed list of the failures it cannot recover from.
- **Application code** (binaries, CLIs, daemons) is used by people. It should resolve errors without human help where possible, and otherwise explain clearly how to fix the problem.

The rules below are mainly for library interfaces. In application glue (a `main`, a one-off tool), `anyhow::Result` with `.context(...)` is acceptable. The author uses that approach for CLIs and daemons himself. Even there, keep typed errors on any module that other code calls.

## 1. Prefer specific enums

Avoid a single opaque type (`anyhow::Result`, `Box<dyn Error>`) in library APIs, and avoid a project-wide `Error` enum where every function shares every variant. Both tell the caller "something can go wrong" without saying what.

Give each function, or each tightly related group of functions, its own enum that lists exactly what can fail:

```rust
pub enum FrobnicateError {
    /// Frobnicate does not accept inputs above this number.
    InputExceeds(u64),
    /// Frobnicate cannot work on Mondays.
    CannotFrobnicateOnMondays,
}

pub fn frobnicate(n: u64) -> Result<String, FrobnicateError>;
```

Why: the type documents the failure modes, the compiler makes callers handle them, and tests can assert exact variants:

```rust
assert_eq!(frobnicate(u64::MAX), Err(FrobnicateError::InputExceeds(MAX_FROB_INPUT)));
```

Having many small error types is fine. In the author's experience Rust code never goes overboard with them.

## 2. Reserve panics for bugs

`panic!`, `unwrap`, `expect` and indexing that can go out of bounds mean "this program has a bug". Don't use them to reject input that may come from users or the outside world, even with a `# Panics` doc section, because people rarely read docs. Return an error, or better, make the bad input unrepresentable (rule 3).

Panics are appropriate for:

- invariants and post-conditions of your own code (`assert!`, `debug_assert!`), such as a tree still being balanced after a removal;
- input that can only come from a serious caller bug, such as an out-of-bounds index or an `Ord` implementation that breaks total ordering.

An `expect` that names the invariant it relies on is fine. A bare `unwrap()` on a fallible operation that depends on input is a finding.

## 3. Lift input validation into types

> Good functions do not panic on invalid inputs. Great functions do not have to validate inputs.

When several functions check the same thing, define a validated type once and take it as the parameter:

```rust
pub struct EmailAddress(String);

impl std::str::FromStr for EmailAddress {
    type Err = MalformedEmailAddress;
    fn from_str(s: &str) -> Result<Self, Self::Err> { /* validate once */ }
}

pub fn send_mail(to: &EmailAddress, cc: &[&EmailAddress], body: &str) -> Result<(), SendMailError>;
// SendMailError no longer needs a MalformedAddress variant.
```

Why: validation moves to the edge where input arrives, invalid states can't be represented, and downstream functions shed a whole class of errors. ("Parse, don't validate.")

## 4. Implement `std::error::Error`

It is the polite thing to do. Callers who just want to box or `anyhow` your error can then do so. Implement `Display` and `Error` by hand or with `thiserror` (if the crate already uses it, or the user approves adding it):

```rust
#[derive(Debug, thiserror::Error)]
pub enum FrobnicateError {
    #[error("cannot frobnicate numbers above {0}")]
    InputExceeds(u64),
    #[error("cannot frobnicate on Mondays (court order)")]
    CannotFrobnicateOnMondays,
}
```

## 5. Describe the problem, not the implementation

Don't make an enum whose variants just wrap each dependency's error:

```rust
// Avoid: this describes how fetch_tx works, not what went wrong.
pub enum FetchTxError {
    IoError(std::io::Error),
    HttpError(http2::Error),
    SerdeError(serde_cbor::Error),
    OpensslError(openssl::ssl::Error),
}
```

This approach has three costs. Low-level errors reach the user with no context (`IO error: Os { code: 2, kind: NotFound, ... }`). Callers have to read your dependencies' docs. And swapping a dependency (openssl for libressl, serde_cbor for ciborium) breaks every caller.

Name the domain failures instead, and carry the data a caller would act on:

```rust
pub enum FetchTxError {
    ConnectionFailed { url: String, reason: String, cause: Option<std::io::Error> },
    TxNotFound(Txid),                       // instead of Ok(None)
    InvalidEncoding { data: Bytes, error_offset: Option<usize>, error_message: String },
    MalformedPublicKey { key_bytes: Vec<u8>, reason: String },
    SignatureVerificationFailed { txid: Txid, pk: PublicKey, sig: Signature },
}
```

Each variant now suggests a response. A malformed key means the user supplied the wrong key. A failed signature means the peer may be tampering, so try another peer.

## 6. Embed, don't wrap

Nesting another error type inside a variant (`EcdsaError { source: ecdsa::Error, context: String }`) leaks implementation details. Nothing ties the variant to the input that caused it, and adding a new backend changes every call site. Flatten the cases into your own enum and merge duplicates:

```rust
pub enum VerifySigError {
    MalformedPublicKey { pk: Vec<u8>, reason: String },
    MalformedSignature { sig: Vec<u8>, reason: String },
    SignatureVerificationFailed { algorithm: Algorithm, pk: Vec<u8>, sig: Vec<u8>, reason: String },
}
```

Wrapping is acceptable in two cases:

- **`std::io::Error`**, together with context such as the operation and the path. It adds no dependency, everyone knows it, and it keeps the OS error code.
- **A lower-level error converted to a `String`**, when the variant around it already says what happened. Check that the string can't contain sensitive data (emails, keys, customer values).

Avoid `Box<dyn Error>` as a variant payload or a return type in library code:

- Callers can only get data out by downcasting, which silently breaks when their version of a transitive dependency differs from yours (0.3 vs 0.4).
- Boxed errors can't be cloned or serialized, so they can't cross process boundaries.

If callers need data from the inner error, embed those fields or add a variant.

## Checklist for writing or reviewing

Go through these for each error type a change touches, and point to the line for any finding:

1. Is there a specific enum for this function or layer, rather than `anyhow`, `Box<dyn Error>` or an umbrella `Error`?
2. Are variants named after the problem (`TxNotFound`, `UnterminatedString`) rather than the dependency (`SerdeError`)?
3. Does any public variant expose a third-party error type? Embed it, or convert it to a descriptive variant.
4. Could callers handling this error read the docs of a crate they don't depend on?
5. Are there `unwrap`/`expect`/`panic!` calls reachable from external input? Return an error or lift the validation.
6. Is the same input validated in more than one place? Introduce a validated type.
7. Do variants carry the typed data a caller needs to act on (ids, paths, offsets), with no secrets in fields or `Display`?
8. Does the type implement `Debug`, `Display` and `std::error::Error`? Is `io::Error` wrapped with its operation and path?
9. Do the tests assert specific variants rather than `is_err()` or the rendered message?
10. Does it follow the crate's own documented conventions, where they exist?

When you propose a change, show the new error type and one call site handling it, so the user can see the experience from the caller's side.
