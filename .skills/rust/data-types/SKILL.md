---
name: rust-data-types
description: Use when writing, changing or reviewing Rust code that defines a struct, enum, type alias or function signature, especially one that returns or passes a tuple, a pair with an Option in it, a bool flag, or several Options or bools whose valid combinations are limited. Also use when a function returns (T, Option<E>), (bool, T) or Option<(A, B)>, or when code checks with unreachable!, expect or a comment that some combination of fields "cannot happen".
---

# Rust data types: algebraic, not ad hoc

Model data with algebraic data types: **structs for "all of these"** (products) and **enums for "exactly one of these"** (sums), nested as needed. The aim is that every value the type admits is a meaningful value, so illegal states can't be represented and the compiler checks every case.

Use this alongside `rust-error-handling`: that skill designs error enums; this one designs everything around them. If the crate has its own conventions file, read it first. It wins where it is stricter.

## Pick the shape from what the data means

| The data is | Use | Not |
|---|---|---|
| a value, or a failure that replaces it | `Result<T, E>` | `(T, Option<E>)`, `(bool, T)`, `Option<T>` plus a separate error out-parameter |
| a value that may be absent, with no reason needed | `Option<T>` | a sentinel (`-1`, `""`, `u32::MAX`) |
| several facts that all exist together | a `struct` with named fields | a tuple, beyond a private two-element helper whose meaning is obvious from its name |
| one of several cases, each with its own data | an `enum` whose variants carry that data | a "kind" field plus Options that are `Some` only for some kinds |
| a two-way choice that has a meaning | a two-variant `enum` (`Escapes::Doubled`, `Escapes::DoubledOrBackslash`) | a `bool` argument (`f(x, false)` says nothing at the call site) |
| a value plus a non-fatal defect, where the value still exists either way | the defect inside the variant that can have it: `CodeSpan(Closure)` with `enum Closure { Closed, Unclosed }`. Only if every kind can carry every defect, a struct with named fields and an `Option` defect | `Result`, which throws the value away; a free `Option<Defect>` beside a kind when only some kinds can have that defect |

The last row is the one exception to "prefer `Result`": a lossless parser keeps a malformed token as a token, so the token is not *replaced* by its error. Choose by asking: **does the value exist when there is an error?** If not, `Result`. If it does, keep both, and attach each defect to the case that can have it, so a nonsense pair (a `Text` token flagged `UnclosedCodeSpan`) can't be built.

## Example: a tuple that was really a `Result`

```rust
// Before: an anonymous pair. Every combination type-checks, including
// (TokenKind::Number, Some(UnterminatedString)), which can never happen,
// and each caller must remember which half means what.
type Classified = (TokenKind, Option<LexErrorKind>);
fn classify_candidate(text: &str, backslash: bool) -> Classified;

// After: an unterminated quoted spelling has no category of its own, so the
// error replaces the value. The recovery policy ("lex it as a Word so the
// tree keeps its text") now lives once, at the one caller, instead of being
// smuggled into every return statement.
fn classify_candidate(text: &str, escapes: Escapes) -> Result<TokenKind, LexErrorKind>;

match classify_candidate(text, escapes) {
    Ok(kind) => (kind, None),
    Err(error) => (TokenKind::Word, Some(error)),
}
```

## Example: keep data with the case it belongs to

```rust
// Before: the caller can check a slice against the wrong quoting.
fn quoting_of(text: &str) -> Option<(Quoting, &str)>;
fn is_closed(quoting: Quoting, quoted: &str, backslash: bool) -> bool;

// After: the text and its quoting are one value, each quoting variant carries
// only what it needs, and the bool became a named choice.
struct Quoted<'src> { text: &'src str, quoting: Quoting<'src> }
enum Quoting<'src> { String(Escapes), Identifier(IdentifierQuote), Dollar { delimiter: &'src str } }
enum Escapes { Doubled, DoubledOrBackslash }
impl Quoted<'_> { fn is_closed(self) -> bool { /* match self.quoting */ } }
```

## Behaviour belongs on the type

Once a case is an enum variant, put the per-case answers on the enum as methods with an exhaustive `match`, such as `kind()`, `unterminated()` and `is_closed()`. A new variant then fails to compile until every question has an answer for it. Avoid `_ =>` arms on your own enums for the same reason.

## Red flags in a diff

- `type X = (A, B)` or a public function returning a tuple of more than two elements, or of two that are not obviously ordered (`(min, max)` is fine).
- `(T, Option<E>)` or `(bool, T)` returned from a function.
- A `bool` parameter that call sites pass as a literal.
- A struct with a `kind` field and several `Option` fields that are `Some` only for certain kinds.
- `unreachable!`, `expect` or a comment saying a combination of fields "can't happen". Split the type so the combination can't be built.
- A constructor or setter that must be called in a particular order, or a value that is invalid until a second call. Use a builder that returns the finished type, or a validated newtype.
- A newtype-worthy primitive passed around raw and validated in several places (see `rust-error-handling`, rule 3).

## Review checklist

1. Does every value of each new type mean something? Try to construct a nonsense value. If you can, split or reshape the type.
2. Is each tuple either private and obvious, or replaced by a named struct, `Result` or enum?
3. Is each `bool` argument a real yes/no, or a named choice that deserves an enum?
4. Do methods on enums `match` exhaustively, without `_ =>` on the crate's own enums?
5. Where a value and a defect coexist (lossless parsing, partial results), are both kept rather than forced into a `Result`, with each defect attached to the variant that can have it?

When proposing a change, show the type before and after and one call site, so the reader sees what the caller gains.
