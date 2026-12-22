# Hardening-23 One grammar engine

Type: task
Status: open
Blocked by: chronicle-m20-base/03

## Goal

Nothing of the `Rule` interpreter is left behind.

M20-03 ports `QUALIFY` and `@stage`, deletes the interpreter and moves `x::type` out of ANSI. This ticket only checks for what it leaves.

## Touches

- about 20 one-line `hook_*` forwarders in `chronicle-parser/src/grammar/hooks.rs`

## Done when

- each forwarder is gone, or its reason is stated; if M20-03 removed them all, this closes with no change
