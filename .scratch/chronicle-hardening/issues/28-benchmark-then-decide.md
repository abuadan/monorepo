# Hardening-28 Benchmark, then decide

Type: task
Status: open
Blocked by: chronicle-m20-base/03, chronicle-hardening/10

## Goal

Speed work is chosen from a measurement.

## Touches

- `choose()` and `longest_match` try every candidate at each token. An index by first token. M20-12 measured hooks at 0.9% to 4.1% slower than the old grammar and left this out on purpose
- `LexicalConfig` is cloned on every parse (`Input::new`), while D90 says `Syntax` shares it. Borrow it
- `join_one_chain` allocates a string per operator. Compare without allocating

Parsing, lowering and rendering were measured to grow linearly up to 16,000 repeats (4,000 errors for rendering); no work is needed there.

## Done when

- each change has a benchmark before and after in the Answer, and one that gains nothing is dropped
