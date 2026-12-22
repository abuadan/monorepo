# Hardening-03, part 1: how deep each construct nests before the stack overflows

Measured 22 December 2026 at 52b8ccd, arm64 macOS (8 cores), rustc 1.100.1. Profiles: the workspace's dev (opt-level **1**), release (opt-level **3**), and dev with `CARGO_PROFILE_DEV_OPT_LEVEL=0`. Nothing here was run on Linux, Windows, x86-64 or under Bazel.

## Answer

- 1,000 levels of every construct is **not** reachable on a 2 MB stack today, and the cheap frame cuts I tried do not get there (they gain about a third at best on the worst construct; five times is needed). A deeper rewrite of lowering and the AST types was not tried. The worst construct needs 11.8 KB a level in dev and 11.3 KB in release to lower; 2 MB allows 2.1 KB. It is not reachable on 8 MB either (709 and 739 levels).
- **Lowering, not parsing, is the limiting phase** for nearly every construct. Raising `MAX_DEPTH` from parser figures alone would make `lower` abort.
- With enough stack it works: all 42 constructs survive 1,000 levels in all 15 phases (630 probes a profile) on a 24 MB stack, in all three profiles.
- If a level is counted once per SQL level, one level can hold every operator precedence level, and then costs up to 25.5 KB (dev, release) or 51.6 KB (opt 0). Plan the stack for that, not for the tidy constructs.

## Method

`rust/crates/chronicle/examples/nesting_probe.rs`, with `MAX_DEPTH` raised to 10^9 and a `probe` module in `chronicle-parser` that runs event parsing and tree building separately.

1. **Bytes per level** (`bytes`): the job runs on a thread whose unused stack was filled with a pattern; the lowest changed word gives the bytes used. Measured at 100, 200, 400 and 800 levels; the tables give the larger of the last two slopes. Slopes under about 100 bytes are partly hidden by a 24 KB floor.
2. **Real overflow** (`bisect`): each probe is a child process, on a thread made with `stack_size`; the deepest surviving level is found to about 0.5%.
3. **Check**: 620 bisected figures against `stack / bytes per level`: largest gap 1.5% (opt 0), 0.6% (dev, release). So dividing is sound, and figures marked `~` are such extrapolations.
4. **Where the bytes go** (`frames`): a signal handler on the overflow walks the frame pointers; `t03/frames.py` names them. The frame sums equal the measured bytes per level exactly.

Input for each phase is prepared on another, 2 GB stack, and results are leaked, so each figure is one phase. `print` is a copy of the CLI's `print_tree` writing to a sink. `views` is a one-call-per-node recursive consumer I wrote: the views crate itself does not recurse. A full `bytes` sweep takes 45 s (dev, release) and 2 min 30 s (opt 0).

"Level" is one repetition of the construct (`nesting_probe check` prints each at 2 levels). All parse without an error at 5 levels, and only `qualify_in` lowers to a `NotChecked` part, so its lowering figures are empty.

## Levels before overflow: first phase to fail

`today` is what `MAX_DEPTH` = 256 allows (measured with the limit put back). `~` is extrapolated; the rest are real overflows. `events` is parsing without tree building. `{:#?}` is left out (see "Other findings").

| construct | today | dev 2 MB | release 2 MB | opt 0 2 MB | dev 8 MB | release 8 MB | opt 0 8 MB |
|---|---|---|---|---|---|---|---|
| paren | 127 | 1000 lower | 1511 events | 532 events | 4002 lower | 6026 events | 2123 events |
| call | 127 | 615 lower | 829 lower | 254 lower | 2461 lower | 3318 lower | 1018 lower |
| case_then | 254 | 1301 events | 1224 lower | 454 lower | 5190 events | 4899 lower | 1826 lower |
| case_operand | 254 | 1267 lower | 1016 lower | 435 lower | 5070 lower | 4064 lower | 1752 lower |
| case_when | 254 | 1301 events | 1224 lower | 454 lower | 5190 events | 4899 lower | 1826 lower |
| case_else | 254 | 1272 lower | 1016 lower | 435 lower | 5070 lower | 4064 lower | 1752 lower |
| not | 254 | 1267 lower | 1224 lower | 730 lower | 5070 lower | 4899 lower | 2933 lower |
| and_paren | 63 | 441 lower | 524 lower | 221 lower | 1765 lower | 2097 lower | 889 lower |
| scalar_subquery | 84 | 207 lower | 244 lower | 120 lower | 830 lower | 976 lower | 482 lower |
| in_select | 50 | 222 lower | 240 lower | 137 lower | 891 lower | 961 lower | 553 lower |
| from_subquery | 127 | 269 lower | 310 lower | 162 events | 1078 lower | 1242 lower | 651 events |
| cte_in_cte | 127 | 748 lower | 1202 lower | 308 lower | 2995 lower | 4809 lower | 1234 lower |
| joined_subquery | 84 | 269 lower | 310 lower | 119 lower | 1078 lower | 1242 lower | 480 lower |
| array | 254 | 1110 lower | 978 lower | 550 events | 4443 lower | 3912 lower | 2202 events |
| type_brackets | 254 | ~16384 views | ~14563 views | ~3048 print | ~65536 views | ~58254 views | ~12192 print |
| row | 127 | 1000 lower | 1511 events | 532 events | 4002 lower | 6026 events | 2123 events |
| left_eq | 126 | 558 lower | 716 lower | 323 lower | 2240 lower | 2864 lower | 1299 lower |
| minus | 254 | 1272 lower | 1224 lower | 730 lower | 5090 lower | 4899 lower | 2933 lower |
| is_null | 254 | 1267 lower | 1224 lower | 765 lower | 5070 lower | 4899 lower | 3072 lower |
| cast | 254 | 1272 lower | 1016 lower | 609 events | 5090 lower | 4064 lower | 2449 events |
| struct | 254 | 845 lower | 879 lower | 430 lower | 3382 lower | 3518 lower | 1729 lower |
| trim | 254 | 1228 events | 1224 lower | 551 events | 4899 events | 4899 lower | 2203 events |
| substring | 254 | 1365 events | 1224 lower | 564 events | 5461 events | 4899 lower | 2259 events |
| extract | 254 | 1267 lower | 1016 lower | 609 events | 5070 lower | 4064 lower | 2449 events |
| between | 63 | 560 lower | 639 lower | 340 lower | 2240 lower | 2557 lower | 1362 lower |
| in_list | 63 | 814 lower | 780 lower | 394 events | 3256 lower | 3120 lower | 1573 events |
| exists | 84 | 199 lower | 223 lower | 108 lower | 800 lower | 894 lower | 434 lower |
| any_select | 50 | 177 lower | 184 lower | 96 lower | 709 lower | 739 lower | 386 lower |
| window_partition | 127 | 834 lower | 766 lower | 343 lower | 3339 lower | 3066 lower | 1377 lower |
| window_order | 84 | 704 lower | 693 lower | 298 lower | 2818 lower | 2774 lower | 1194 lower |
| window_frame | 126 | 903 lower | 829 lower | 328 events | 3615 lower | 3318 lower | 1309 events |
| named_window | 84 | 221 lower | 239 lower | 127 lower | 884 lower | 954 lower | 510 lower |
| having | 50 | 222 lower | 240 lower | 138 lower | 891 lower | 961 lower | 555 lower |
| group_by | 84 | 233 lower | 251 lower | 145 lower | 932 lower | 1004 lower | 585 lower |
| order_by | 84 | 221 lower | 243 lower | 140 lower | 887 lower | 970 lower | 564 lower |
| limit | 84 | 240 lower | 255 lower | 153 events | 960 lower | 1022 lower | 615 events |
| join_on_in | 50 | 222 lower | 240 lower | 100 lower | 891 lower | 961 lower | 404 lower |
| union_brackets | 84 | 313 lower | 307 lower | 174 lower | 1251 lower | 1227 lower | 702 lower |
| query_brackets | 127 | 748 lower | 848 events | 334 events | 2995 lower | 3382 events | 1337 events |
| query_limit | 127 | 441 lower | 489 lower | 334 events | 1765 lower | 1956 lower | 1337 events |
| colon_cast | 253 | 1267 lower | 1224 lower | 599 lower | 5070 lower | 4899 lower | 2406 lower |
| qualify_in | 50 | 397 events | 373 events | 136 events | 1583 events | 1489 events | 547 events |

At today's limit nothing overflows 2 MB, even at opt 0: the closest are `from_subquery` parsing at 1.56 MB and `exists` lowering at 1.54 MB. In dev the most is 0.94 MB.

## Levels on 2 MB, by heavy phase

| construct | dev parse | dev lower | dev Debug | dev clone | release parse | release lower | release Debug | release clone | o0 parse | o0 lower | o0 Debug | o0 clone |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| paren | 1351 | 1000 | >10000 | >10000 | 1511 | 1724 | >10000 | >10000 | 532 | 702 | >10000 | >10000 |
| call | 2630 | 615 | 1604 | 1092 | 2630 | 829 | 1604 | 1217 | 1418 | 254 | ~992 | ~598 |
| case_then | 1301 | 1611 | 1730 | 1618 | 1399 | 1224 | 1730 | 1598 | 498 | 454 | ~1101 | ~548 |
| case_operand | 1399 | 1267 | 2383 | 1618 | 1494 | 1016 | 2383 | 1598 | 583 | 435 | ~1472 | ~929 |
| case_when | 1301 | 1611 | 1730 | 1618 | 1399 | 1224 | 1730 | 1598 | 498 | 454 | ~1120 | ~548 |
| case_else | 1399 | 1272 | 2383 | 1618 | 1494 | 1016 | 2383 | 1598 | 583 | 435 | ~1440 | ~929 |
| not | 3131 | 1267 | 3120 | 1618 | 6241 | 1224 | 3131 | 1602 | 2072 | 730 | ~1771 | ~949 |
| and_paren | 945 | 441 | 1529 | 1618 | 1057 | 524 | 1529 | 1598 | 394 | 221 | ~978 | ~618 |
| scalar_subquery | 546 | 207 | 859 | 479 | 516 | 244 | 859 | 457 | 186 | 120 | ~615 | ~352 |
| in_select | 388 | 222 | 862 | 449 | 363 | 240 | 862 | 430 | 140 | 137 | ~636 | ~439 |
| from_subquery | 488 | 269 | 988 | 681 | 448 | 310 | 988 | 641 | 162 | 163 | ~789 | ~489 |
| cte_in_cte | 1618 | 748 | 1206 | 1820 | 1579 | 1202 | 1206 | 1560 | 418 | 308 | ~1024 | ~845 |
| joined_subquery | 400 | 269 | 742 | 679 | 377 | 310 | 742 | 639 | 134 | 119 | ~582 | ~326 |
| array | 1365 | 1110 | 2740 | 1206 | 1529 | 978 | 2740 | 1598 | 550 | 622 | ~1456 | ~704 |
| type_brackets | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 | >10000 |
| row | 1351 | 1000 | 2740 | 1206 | 1511 | 1724 | 2740 | 1598 | 532 | 702 | ~1456 | ~704 |
| left_eq | 1351 | 558 | 2427 | 1618 | 1511 | 716 | 2427 | 1598 | 530 | 323 | ~1506 | ~910 |
| minus | 3131 | 1272 | 3131 | 1618 | 6241 | 1224 | 3131 | 1598 | 2072 | 730 | ~1771 | ~949 |
| is_null | >10000 | 1267 | 2978 | 1618 | >10000 | 1224 | 2978 | 1598 | >10000 | 765 | ~1771 | ~949 |
| cast | 1461 | 1272 | 2989 | 1618 | 1511 | 1016 | 2989 | 1598 | 609 | 751 | ~1771 | ~949 |
| struct | 1328 | 845 | 1963 | 1618 | 1477 | 879 | 1963 | 1598 | 550 | 430 | ~1191 | ~621 |
| trim | 1228 | 1611 | 1992 | 1618 | 1429 | 1224 | 1992 | 1598 | 551 | 662 | ~1159 | ~652 |
| substring | 1365 | 1611 | 1992 | 1618 | 1461 | 1224 | 1992 | 1598 | 564 | 662 | ~1159 | ~652 |
| extract | 1461 | 1267 | 3120 | 1618 | 1511 | 1016 | 3131 | 1598 | 609 | 718 | ~1771 | ~949 |
| between | 945 | 560 | 2849 | 1618 | 1057 | 639 | 2849 | 1598 | 394 | 340 | ~1680 | ~949 |
| in_list | 945 | 814 | 1934 | 1206 | 1057 | 780 | 1934 | 1217 | 394 | 401 | ~1129 | ~682 |
| exists | 524 | 199 | 995 | 479 | 451 | 223 | 995 | 457 | 188 | 108 | ~728 | ~448 |
| any_select | 371 | 177 | 504 | 301 | 354 | 184 | 504 | 291 | 140 | 96 | ~337 | ~204 |
| window_partition | 1351 | 834 | 1414 | 900 | 1252 | 766 | 1414 | 1101 | 445 | 343 | ~916 | ~598 |
| window_order | 1074 | 704 | 1133 | 888 | 1074 | 693 | 1133 | 894 | 330 | 298 | ~784 | ~557 |
| window_frame | 995 | 903 | 1052 | 1110 | 1019 | 829 | 1052 | 1101 | 328 | 336 | ~753 | ~689 |
| named_window | 411 | 221 | 644 | 398 | 386 | 239 | 644 | 417 | 136 | 127 | ~468 | ~303 |
| having | 388 | 222 | 865 | 449 | 363 | 240 | 865 | 430 | 140 | 138 | ~636 | ~439 |
| group_by | 437 | 233 | 906 | 435 | 401 | 251 | 906 | 457 | 153 | 145 | ~639 | ~382 |
| order_by | 418 | 221 | 995 | 718 | 390 | 243 | 995 | 677 | 141 | 140 | ~716 | ~506 |
| limit | 437 | 240 | 1184 | 859 | 403 | 255 | 1184 | 789 | 153 | 159 | ~845 | ~665 |
| join_on_in | 325 | 222 | 597 | 449 | 311 | 240 | 597 | 430 | 114 | 100 | ~428 | ~250 |
| union_brackets | 959 | 313 | 2122 | 2016 | 691 | 307 | 2122 | 2148 | 318 | 174 | ~1524 | ~1379 |
| query_brackets | 1027 | 748 | >10000 | >10000 | 848 | 1202 | >10000 | >10000 | 334 | 590 | >10000 | >10000 |
| query_limit | 1027 | 441 | 3131 | 1826 | 848 | 489 | 3131 | 1565 | 334 | 372 | ~2570 | ~2221 |
| colon_cast | >10000 | 1267 | 2978 | 1618 | >10000 | 1224 | 2978 | 1602 | >10000 | 599 | ~1771 | ~949 |
| qualify_in | 397 | >10000 | >10000 | >10000 | 373 | >10000 | >10000 | >10000 | 136 | >10000 | >10000 | >10000 |

## Mixed shapes: what one SQL level can cost

Bytes per level, extrapolate by dividing. `operators_paren` is `a OR a AND NOT a = a + a * - ( .. )`; `operators_select` is the same with `(SELECT a FROM t WHERE ..)`.

| construct | profile | parse | lower | Debug | clone | eq | drop AST | drop tree | print |
|---|---|---|---|---|---|---|---|---|---|
| operators_paren | dev | 6256 | 18672 | 8224 | 9072 | 464 | 736 | 768 | 897 |
| operators_paren | release | 5024 | 18560 | 8224 | 9184 | 400 | 448 | 640 | 1025 |
| operators_paren | opt 0 | 12832 | 40816 | 13088 | 21376 | 8176 | 2208 | 3840 | 5504 |
| operators_select | dev | 9440 | 25472 | 10336 | 13456 | 608 | 962 | 1056 | 1233 |
| operators_select | release | 8832 | 25536 | 10336 | 13776 | 624 | 624 | 880 | 1409 |
| operators_select | opt 0 | 22400 | 51616 | 15968 | 26048 | 9568 | 2610 | 5280 | 7568 |

Probed for real at 1,000 levels of `operators_select`: parse, lower, clone and Debug survive on 64 MB in all three profiles; dropping the tree and the AST, `eq`, `hash` and `visit` survive on **2 MB** in dev and release. At opt 0 dropping the tree would not (5.3 MB, extrapolated).

## Where the bytes go

Lowering `any_select` (`a = ANY (SELECT a FROM t WHERE ..)`), dev, 11,824 bytes in 9 frames: `clause` 2256, `query_parts` 2240, `query_operand` 1952 (with `select` inlined), `operand` 1296 twice (with `expr` and `expr_kind` inlined), `chain` 976, `query_or_operand` 800, `condition` 624, `link` 384. Two causes:

- **AST values are returned by value**, and each caller holds one or more copies: `Select` 560 bytes, `Join` 360, `Cte` 312, `Query` 232, `SelectItem` 192, `Expr` 152, `ExprKind` 136 (its largest variant is `WindowCall`).
- **Inlining** puts the locals of arms not taken (every clause, every expression kind) into the recursive frame.

Parsing `any_select`, dev, 5,664 bytes in 26 frames: `run_hook` 496 four times (35%; a `FROM` or join level has five), `expr_bp_at_depth` 576 twice, `parse_clauses`' guard 320, the `Quantified` closure 288, `parse_set_operand` 272 (it builds an error's word list in the same function). `run_hook` holds a `ParserApi` that contains the whole `Parser` by value, plus the fresh parser of `lend` and the copy of `give_back`.

`clone` is derived: `Select` 1936, `ExprKind` 1296 each, `Query` 1152, because each field or arm gets its own slot. `Debug` is std's builders, 37 small frames, so nothing in Chronicle's types can shrink it much.

None of these can become loops cheaply: the parser recurses through dialect hooks (`SyntaxHook::parse` calling `ParserApi`), which is public API (D73, D90). Printing, and dropping the tree, can (below).

## Trial changes (the harness and the changes were throwaway and are not kept)

| change | effect |
|---|---|
| 1. `run_hook` moves the parser in and out in place (`mem::swap`, out-of-line helpers) | dev: `run_hook` 496 to 336 bytes, parsing `any_select` 5664 to 5024. Release: 5936 to 5744 |
| 2. also: error constructors and recovery `#[cold] #[inline(never)]`, `parse_set_operand`'s error in its own function | `any_select` 4640 in dev, 3696 in release. All constructs, median: -14% dev, -29% release |
| 3. every `Lowerer` method `#[inline(never)]` | `any_select` 11824 to 8752 (dev), 11344 to 7488 (release). Median only -9% and -15%, and some get worse: `case_when` x1.5 in dev, `cte_in_cte` x1.9 in release |

After all three, 13 of 42 constructs still cannot parse 1,000 levels on 2 MB in either profile, and 26 (dev) and 24 (release) cannot be lowered; the worst lowering allows about 240 levels in dev and 280 in release (extrapolated). The trials were measured for stack only: I did not run the tests or time them.

A loop for dropping the tree was also tried in the harness (`drop_green_flat`: hold each node's children before freeing it, through rowan's public API). It uses constant stack (10,000 levels of `operators_select` on 2 MB, dev and opt 0) and is no slower (1.7 to 2.0 ms against 1.8 to 5.0 ms at 10,000 `in_select` levels, release, two runs).

## A growable stack (`stacker`): from reasoning, not tried

It would run a closure on a newly mapped segment when little stack is left, so recursion continues on any thread, whatever its size.

**Solves**: every recursion that passes through our code often enough. Parsing, hooks included (`Parser::nested` and `run_hook`); lowering (`Lowerer::expr` and `query`); `Clone`, `Debug`, `Eq` and `Hash` if `Expr` and `Query` implement them by hand with a check; visitors, a caller's included, if the check sits in the walk functions (`walk::expr`, `walk::query`) and the caller recurses through them.

**Does not solve**

- **`Drop`.** Drop glue has no place for a check. A manual `Drop` on `Expr` or `Query` forbids moving fields out of them, which lowering does (`chain`). Rowan's nodes drop in rowan's code. Dropping must fit the caller's stack or be a loop.
- **A caller's own recursion** over syntax nodes, views or AST fields, on the caller's thread.
- **A `SyntaxNode` that outlives its `Parse`**: the last holder frees the tree, recursively, wherever it is.
- **Unbounded depth.** It turns stack into mapped memory, so a limit is still needed.
- **Platforms without support** (WebAssembly, for one, as far as I know): there it does nothing.

It brings assembly built by a build script, in both Cargo and Bazel, and needs approval.

## Recommended design

1. **`stacker` checks** at the points listed under "Solves". Not one per phase: one per recursive entry.
2. **Limit: 1,000 SQL levels**, one constant for every dialect, counted once per level. What sets it is what cannot grow: dropping the tree costs up to 1,056 bytes a level in dev, so 1,000 levels use half of a 2 MB thread.
3. **Keep counting what nests without a bracket**: prefix chains, postfix chains, `::`, array brackets. Operator precedence levels need no count, because the dialect's table bounds them.
4. **Loops for what is ours and simple**: `print_tree` in the CLI (rowan's preorder walk), and `Drop` for `Parse`.
5. Trial changes 1 and 2 are worth taking for their own sake, not for the limit.

**Cost**: one dependency with a native build; hand-written `Clone` and `Debug` for `Expr` and `Query`; at 1,000 levels of the worst mix, about 26 MB of temporary stack in dev and release and 52 MB at opt 0 (extrapolated). The time of the checks is not measured.

**Without the dependency**: run deep inputs on one scoped thread with a 64 MB stack, starting over there when the caller's stack budget is reached. A spawn costs about 50 to 100 us (`SELECT 1` parses in 1.7 us, so it must be only for deep input). This covers parsing and lowering, which is what 24 MB was verified for. It does not cover `Clone` and `Debug` on a caller's 2 MB thread: they stop at 301 and 504 levels of `any_select` in dev, so the ticket's "every library layer" would not be met.

## Other findings

Times are from a few runs on a machine other processes were using, so read them as orders of size.

- **`{:#?}` of a nested AST is cubic**: `in_select` in release takes about 0.35 s at 25 levels, 3 s at 50 (today's limit), 22 to 26 s at 100, over 60 s at 200. Each write passes through one std adapter per level. A test at 1,000 levels must use `{:?}`.
- **Tree building is quadratic** for nodes with up to three children: rowan's node cache rehashes whole subtrees recursively. 5,000, 10,000 and 20,000 parentheses take about 90 ms, 350 ms and 1.4 s (release). So the limit also bounds time.
- `print_tree` is quadratic from its indentation (0.6 to 1.1 s at 10,000 `in_select` levels, release).
- At 1,000 `in_select` levels in release parsing takes 5 to 6 ms and lowering 3.5 ms.
- The binder uses little today (at most 304 bytes a level) because it stops at subqueries. When M22 binds them it will recurse and needs the same check.

## Not measured

Linux, Windows, x86-64; Bazel builds; `stacker` itself; the time of the trial changes; whether tests pass with them; stack used by dialect hooks outside the built-in dialects; views as a real tool would walk them; `{:#?}` past 40 levels (its slope is from 10 to 40); constructs in `MERGE`, `INSERT`, `UPDATE` and column defaults; dialects other than ansi, except one construct each for postgres and snowflake.

## Bytes per level, every phase

`0` means under the floor, not free.

### dev (opt-level 1)

| construct | events | tree | print | views | lower | visit | visit_mut | debug | debug_pretty | eq | hash | clone | bind | drop_ast | green_eq | drop_green |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| paren | 1552 | 13 | 111 | 128 | 2096 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 35 | 96 |
| call | 800 | 72 | 227 | 256 | 3408 | 96 | 96 | 1312 | 1952 | 36 | 192 | 1920 | 176 | 36 | 96 | 192 |
| case_then | 1616 | 0 | 224 | 256 | 1296 | 96 | 96 | 1216 | 1728 | 144 | 96 | 1296 | 176 | 36 | 96 | 192 |
| case_operand | 1504 | 0 | 112 | 128 | 1648 | 96 | 96 | 880 | 1264 | 112 | 96 | 1296 | 176 | 36 | 36 | 96 |
| case_when | 1616 | 0 | 224 | 256 | 1296 | 96 | 96 | 1216 | 1728 | 144 | 96 | 1296 | 176 | 36 | 96 | 192 |
| case_else | 1504 | 0 | 112 | 128 | 1648 | 0 | 0 | 880 | 1264 | 4 | 96 | 1296 | 0 | 36 | 36 | 96 |
| not | 672 | 13 | 112 | 128 | 1648 | 0 | 0 | 672 | 928 | 4 | 96 | 1296 | 0 | 36 | 36 | 96 |
| and_paren | 2224 | 0 | 225 | 256 | 4752 | 96 | 96 | 1376 | 2016 | 80 | 96 | 1296 | 176 | 128 | 96 | 192 |
| scalar_subquery | 3840 | 287 | 563 | 640 | 10096 | 176 | 176 | 2448 | 3472 | 192 | 320 | 4385 | 0 | 288 | 240 | 480 |
| in_select | 5408 | 0 | 561 | 640 | 9408 | 128 | 128 | 2432 | 3456 | 96 | 224 | 4672 | 0 | 208 | 240 | 480 |
| from_subquery | 4304 | 0 | 561 | 640 | 7776 | 144 | 144 | 2128 | 3024 | 240 | 304 | 3088 | 0 | 256 | 240 | 480 |
| cte_in_cte | 1296 | 0 | 449 | 512 | 2800 | 35 | 35 | 1744 | 2384 | 144 | 96 | 1152 | 0 | 112 | 192 | 384 |
| joined_subquery | 5248 | 0 | 673 | 768 | 7776 | 144 | 144 | 2832 | 3984 | 240 | 304 | 3088 | 0 | 288 | 288 | 576 |
| array | 1536 | 0 | 113 | 128 | 1888 | 96 | 96 | 768 | 1152 | 80 | 96 | 1744 | 176 | 36 | 35 | 96 |
| type_brackets | 0 | 13 | 112 | 128 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 36 | 96 |
| row | 1552 | 0 | 113 | 128 | 2096 | 96 | 96 | 768 | 1152 | 80 | 96 | 1744 | 176 | 36 | 35 | 96 |
| left_eq | 1552 | 0 | 224 | 256 | 3744 | 96 | 96 | 864 | 1248 | 80 | 96 | 1296 | 176 | 36 | 96 | 192 |
| minus | 672 | 13 | 113 | 128 | 1648 | 0 | 0 | 672 | 880 | 4 | 96 | 1296 | 0 | 36 | 35 | 96 |
| is_null | 0 | 0 | 112 | 128 | 1648 | 0 | 0 | 704 | 960 | 112 | 96 | 1296 | 0 | 36 | 36 | 96 |
| cast | 1440 | 0 | 112 | 128 | 1648 | 0 | 0 | 704 | 944 | 80 | 96 | 1296 | 0 | 36 | 36 | 96 |
| struct | 1584 | 0 | 113 | 128 | 2480 | 96 | 96 | 1072 | 1584 | 80 | 96 | 1296 | 176 | 36 | 35 | 96 |
| trim | 1712 | 0 | 112 | 128 | 1296 | 96 | 96 | 1056 | 1568 | 36 | 96 | 1296 | 176 | 36 | 36 | 96 |
| substring | 1536 | 0 | 112 | 128 | 1296 | 96 | 96 | 1056 | 1568 | 36 | 96 | 1296 | 176 | 36 | 36 | 96 |
| extract | 1440 | 0 | 112 | 128 | 1648 | 0 | 0 | 672 | 928 | 4 | 96 | 1296 | 0 | 36 | 36 | 96 |
| between | 2224 | 0 | 225 | 256 | 3744 | 0 | 0 | 736 | 992 | 4 | 96 | 1296 | 0 | 36 | 96 | 192 |
| in_list | 2224 | 0 | 225 | 256 | 2576 | 96 | 96 | 1088 | 1600 | 36 | 96 | 1744 | 176 | 36 | 96 | 192 |
| exists | 4000 | 0 | 561 | 640 | 10480 | 176 | 176 | 2112 | 3008 | 96 | 176 | 4384 | 0 | 227 | 240 | 480 |
| any_select | 5664 | 0 | 561 | 640 | 11824 | 272 | 272 | 4160 | 5952 | 256 | 368 | 6976 | 0 | 400 | 240 | 480 |
| window_partition | 1552 | 0 | 225 | 256 | 2512 | 36 | 36 | 1488 | 2128 | 80 | 160 | 2336 | 39 | 96 | 96 | 192 |
| window_order | 1952 | 0 | 449 | 512 | 2976 | 36 | 36 | 1856 | 2624 | 80 | 224 | 2368 | 39 | 36 | 192 | 384 |
| window_frame | 2112 | 0 | 338 | 384 | 2320 | 112 | 128 | 2000 | 2896 | 112 | 160 | 1888 | 128 | 36 | 144 | 288 |
| named_window | 5104 | 0 | 673 | 768 | 9488 | 176 | 176 | 3264 | 4672 | 320 | 320 | 5280 | 0 | 272 | 288 | 576 |
| having | 5408 | 0 | 561 | 640 | 9408 | 128 | 128 | 2432 | 3456 | 128 | 224 | 4672 | 0 | 208 | 240 | 480 |
| group_by | 4800 | 0 | 449 | 512 | 8992 | 176 | 176 | 2320 | 3344 | 192 | 224 | 4832 | 0 | 224 | 192 | 384 |
| order_by | 5024 | 0 | 562 | 640 | 9456 | 96 | 96 | 2112 | 3008 | 144 | 224 | 2928 | 0 | 112 | 240 | 480 |
| limit | 4800 | 0 | 449 | 512 | 8736 | 96 | 96 | 1776 | 2544 | 64 | 176 | 2448 | 0 | 112 | 192 | 384 |
| join_on_in | 6464 | 0 | 784 | 896 | 9408 | 128 | 128 | 3520 | 5056 | 224 | 336 | 4672 | 0 | 258 | 336 | 672 |
| union_brackets | 2192 | 0 | 338 | 384 | 6704 | 35 | 35 | 992 | 1504 | 80 | 96 | 1040 | 0 | 36 | 144 | 288 |
| query_brackets | 2048 | 72 | 225 | 256 | 2800 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 96 | 192 |
| query_limit | 2048 | 72 | 225 | 256 | 4752 | 35 | 35 | 672 | 834 | 4 | 64 | 1152 | 240 | 112 | 96 | 192 |
| colon_cast | 0 | 13 | 112 | 128 | 1648 | 0 | 0 | 704 | 960 | 80 | 96 | 1296 | 0 | 36 | 36 | 96 |
| qualify_in | 5296 | 0 | 561 | 640 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 240 | 480 |

### release (opt-level 3)

| construct | events | tree | print | views | lower | visit | visit_mut | debug | debug_pretty | eq | hash | clone | bind | drop_ast | green_eq | drop_green |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| paren | 1392 | 0 | 130 | 144 | 1216 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 35 | 80 |
| call | 800 | 48 | 259 | 288 | 2528 | 96 | 96 | 1312 | 1952 | 80 | 112 | 1728 | 176 | 64 | 96 | 160 |
| case_then | 1504 | 0 | 256 | 288 | 1712 | 96 | 96 | 1216 | 1728 | 80 | 112 | 1312 | 176 | 64 | 96 | 160 |
| case_operand | 1408 | 0 | 128 | 144 | 2064 | 96 | 96 | 880 | 1264 | 80 | 112 | 1312 | 176 | 64 | 36 | 80 |
| case_when | 1504 | 0 | 256 | 288 | 1712 | 96 | 96 | 1216 | 1728 | 80 | 112 | 1312 | 176 | 64 | 96 | 160 |
| case_else | 1408 | 0 | 128 | 144 | 2064 | 0 | 0 | 880 | 1264 | 0 | 0 | 1312 | 0 | 64 | 36 | 80 |
| not | 336 | 0 | 128 | 144 | 1712 | 0 | 0 | 672 | 928 | 0 | 0 | 1312 | 0 | 64 | 36 | 80 |
| and_paren | 1984 | 0 | 257 | 288 | 4000 | 96 | 96 | 1376 | 2016 | 80 | 112 | 1312 | 176 | 64 | 96 | 160 |
| scalar_subquery | 4064 | 215 | 643 | 720 | 8592 | 192 | 192 | 2448 | 3472 | 224 | 240 | 4592 | 0 | 240 | 240 | 400 |
| in_select | 5792 | 0 | 641 | 720 | 8720 | 192 | 192 | 2432 | 3456 | 224 | 240 | 4880 | 0 | 144 | 240 | 400 |
| from_subquery | 4688 | 0 | 641 | 720 | 6752 | 192 | 192 | 2128 | 3024 | 224 | 240 | 3280 | 0 | 224 | 240 | 400 |
| cte_in_cte | 1328 | 0 | 513 | 576 | 1744 | 80 | 80 | 1744 | 2384 | 112 | 112 | 1344 | 0 | 160 | 192 | 320 |
| joined_subquery | 5568 | 0 | 768 | 865 | 6752 | 192 | 192 | 2832 | 3984 | 224 | 240 | 3280 | 0 | 272 | 288 | 480 |
| array | 1376 | 0 | 129 | 144 | 2144 | 96 | 96 | 768 | 1152 | 80 | 112 | 1312 | 176 | 64 | 35 | 80 |
| type_brackets | 0 | 0 | 128 | 144 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 36 | 80 |
| row | 1392 | 0 | 128 | 144 | 1216 | 96 | 96 | 768 | 1152 | 80 | 112 | 1312 | 176 | 64 | 35 | 80 |
| left_eq | 1392 | 0 | 256 | 288 | 2928 | 96 | 96 | 864 | 1248 | 80 | 112 | 1312 | 176 | 64 | 96 | 160 |
| minus | 336 | 0 | 128 | 144 | 1712 | 0 | 0 | 672 | 877 | 0 | 0 | 1312 | 0 | 64 | 35 | 80 |
| is_null | 0 | 0 | 128 | 144 | 1712 | 0 | 0 | 704 | 960 | 80 | 112 | 1312 | 0 | 64 | 36 | 80 |
| cast | 1392 | 0 | 128 | 144 | 2064 | 0 | 0 | 704 | 941 | 80 | 112 | 1312 | 0 | 64 | 36 | 80 |
| struct | 1424 | 0 | 128 | 144 | 2384 | 96 | 96 | 1072 | 1584 | 80 | 112 | 1312 | 176 | 64 | 35 | 80 |
| trim | 1472 | 0 | 128 | 144 | 1712 | 96 | 96 | 1056 | 1568 | 80 | 112 | 1312 | 176 | 64 | 36 | 80 |
| substring | 1440 | 0 | 128 | 144 | 1712 | 96 | 96 | 1056 | 1568 | 80 | 112 | 1312 | 176 | 64 | 36 | 80 |
| extract | 1392 | 0 | 128 | 144 | 2064 | 0 | 0 | 672 | 928 | 0 | 0 | 1312 | 0 | 64 | 36 | 80 |
| between | 1984 | 0 | 256 | 288 | 3280 | 0 | 0 | 736 | 992 | 0 | 0 | 1312 | 0 | 64 | 96 | 160 |
| in_list | 1984 | 0 | 256 | 288 | 2688 | 96 | 96 | 1088 | 1600 | 36 | 112 | 1728 | 176 | 64 | 96 | 160 |
| exists | 4656 | 0 | 641 | 720 | 9376 | 192 | 192 | 2112 | 3008 | 224 | 240 | 4592 | 0 | 176 | 240 | 400 |
| any_select | 5936 | 0 | 641 | 720 | 11344 | 288 | 288 | 4160 | 5952 | 304 | 352 | 7216 | 0 | 307 | 240 | 400 |
| window_partition | 1680 | 0 | 256 | 288 | 2736 | 96 | 96 | 1488 | 2128 | 64 | 80 | 1904 | 39 | 128 | 96 | 160 |
| window_order | 1952 | 0 | 513 | 576 | 3024 | 96 | 96 | 1856 | 2624 | 64 | 80 | 2352 | 39 | 64 | 192 | 320 |
| window_frame | 2064 | 0 | 386 | 432 | 2528 | 96 | 96 | 2000 | 2896 | 96 | 80 | 1904 | 39 | 64 | 144 | 240 |
| named_window | 5440 | 0 | 769 | 864 | 8784 | 192 | 192 | 3264 | 4672 | 320 | 240 | 5040 | 0 | 240 | 288 | 480 |
| having | 5792 | 0 | 641 | 720 | 8720 | 192 | 192 | 2432 | 3456 | 224 | 240 | 4880 | 0 | 144 | 240 | 400 |
| group_by | 5232 | 0 | 513 | 576 | 8352 | 192 | 192 | 2320 | 3344 | 272 | 240 | 4592 | 0 | 176 | 192 | 320 |
| order_by | 5392 | 0 | 642 | 720 | 8640 | 80 | 80 | 2112 | 3008 | 112 | 112 | 3104 | 0 | 129 | 240 | 400 |
| limit | 5216 | 0 | 513 | 576 | 8208 | 80 | 80 | 1776 | 2544 | 144 | 112 | 2656 | 0 | 128 | 192 | 320 |
| join_on_in | 6752 | 0 | 896 | 1008 | 8720 | 192 | 192 | 3520 | 5056 | 224 | 240 | 4880 | 0 | 209 | 336 | 560 |
| union_brackets | 3040 | 0 | 386 | 432 | 6832 | 112 | 112 | 992 | 1504 | 64 | 96 | 976 | 0 | 64 | 144 | 240 |
| query_brackets | 2480 | 48 | 257 | 288 | 1744 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 96 | 160 |
| query_limit | 2480 | 48 | 257 | 288 | 4288 | 80 | 80 | 672 | 830 | 112 | 112 | 1344 | 304 | 64 | 96 | 160 |
| colon_cast | 0 | 0 | 128 | 144 | 1712 | 0 | 0 | 704 | 960 | 80 | 112 | 1312 | 0 | 64 | 36 | 80 |
| qualify_in | 5632 | 0 | 641 | 720 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 240 | 400 |

### opt-level 0

| construct | events | tree | print | views | lower | visit | visit_mut | debug | debug_pretty | eq | hash | clone | bind | drop_ast | green_eq | drop_green |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| paren | 3936 | 72 | 688 | 240 | 2960 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 576 | 480 |
| call | 1472 | 143 | 1377 | 480 | 8208 | 1056 | 1056 | 2112 | 2752 | 1328 | 1072 | 3504 | 1056 | 368 | 1152 | 960 |
| case_then | 4192 | 0 | 1376 | 480 | 4576 | 896 | 896 | 1904 | 2416 | 1200 | 992 | 3824 | 896 | 336 | 1152 | 960 |
| case_operand | 3584 | 0 | 688 | 240 | 4768 | 896 | 896 | 1424 | 1808 | 1008 | 768 | 2256 | 896 | 176 | 576 | 480 |
| case_when | 4192 | 0 | 1376 | 480 | 4576 | 896 | 896 | 1872 | 2384 | 1200 | 992 | 3824 | 896 | 336 | 1152 | 960 |
| case_else | 3584 | 0 | 688 | 240 | 4768 | 896 | 896 | 1456 | 1840 | 1008 | 768 | 2256 | 896 | 176 | 576 | 480 |
| not | 1008 | 72 | 688 | 240 | 2848 | 896 | 896 | 1184 | 1440 | 928 | 704 | 2208 | 896 | 144 | 576 | 480 |
| and_paren | 5312 | 0 | 1376 | 480 | 9392 | 896 | 896 | 2144 | 2784 | 1264 | 1040 | 3392 | 896 | 384 | 1152 | 960 |
| scalar_subquery | 11264 | 573 | 3440 | 1200 | 17312 | 1776 | 1776 | 3408 | 4432 | 1696 | 1344 | 5952 | 0 | 608 | 2880 | 2400 |
| in_select | 14880 | 0 | 3440 | 1200 | 15088 | 1664 | 1664 | 3296 | 4320 | 1536 | 1168 | 4768 | 0 | 449 | 2880 | 2400 |
| from_subquery | 12880 | 0 | 3440 | 1200 | 12784 | 1040 | 1040 | 2656 | 3552 | 864 | 752 | 4288 | 0 | 576 | 2880 | 2400 |
| cte_in_cte | 5008 | 0 | 2752 | 960 | 6768 | 432 | 432 | 2048 | 2688 | 512 | 480 | 2480 | 0 | 352 | 2304 | 1920 |
| joined_subquery | 15536 | 0 | 4128 | 1440 | 17392 | 1184 | 1184 | 3600 | 4752 | 1168 | 1072 | 6432 | 0 | 816 | 3456 | 2880 |
| array | 3808 | 0 | 688 | 240 | 3344 | 896 | 896 | 1440 | 1824 | 1136 | 944 | 2976 | 896 | 288 | 576 | 480 |
| type_brackets | 0 | 72 | 688 | 240 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 576 | 480 |
| row | 3936 | 0 | 688 | 240 | 2960 | 896 | 896 | 1440 | 1824 | 1136 | 944 | 2976 | 896 | 288 | 576 | 480 |
| left_eq | 3936 | 0 | 1376 | 480 | 6432 | 896 | 896 | 1392 | 1776 | 992 | 752 | 2304 | 896 | 192 | 1152 | 960 |
| minus | 1008 | 72 | 688 | 240 | 2848 | 896 | 896 | 1184 | 1440 | 928 | 704 | 2208 | 896 | 144 | 576 | 480 |
| is_null | 0 | 0 | 688 | 240 | 2720 | 896 | 896 | 1184 | 1440 | 928 | 704 | 2208 | 896 | 144 | 576 | 480 |
| cast | 3424 | 0 | 688 | 240 | 2768 | 896 | 896 | 1184 | 1440 | 928 | 704 | 2208 | 896 | 144 | 576 | 480 |
| struct | 3808 | 0 | 688 | 240 | 4832 | 896 | 896 | 1760 | 2272 | 1200 | 992 | 3376 | 896 | 336 | 576 | 480 |
| trim | 3792 | 0 | 688 | 240 | 3136 | 896 | 896 | 1808 | 2320 | 1264 | 1024 | 3216 | 896 | 320 | 576 | 480 |
| substring | 3712 | 0 | 688 | 240 | 3136 | 896 | 896 | 1808 | 2320 | 1264 | 1024 | 3216 | 896 | 320 | 576 | 480 |
| extract | 3424 | 0 | 688 | 240 | 2896 | 896 | 896 | 1184 | 1440 | 928 | 704 | 2208 | 896 | 144 | 576 | 480 |
| between | 5312 | 0 | 1376 | 480 | 6128 | 896 | 896 | 1248 | 1504 | 928 | 704 | 2208 | 896 | 144 | 1152 | 960 |
| in_list | 5312 | 0 | 1376 | 480 | 5168 | 896 | 896 | 1856 | 2368 | 1280 | 1056 | 3072 | 896 | 336 | 1152 | 960 |
| exists | 11120 | 0 | 3440 | 1200 | 19232 | 1664 | 1664 | 2880 | 3776 | 1392 | 1056 | 4672 | 0 | 400 | 2880 | 2400 |
| any_select | 14864 | 0 | 3440 | 1200 | 21648 | 3456 | 3456 | 6208 | 8000 | 3584 | 2800 | 10272 | 0 | 928 | 2880 | 2400 |
| window_partition | 4688 | 0 | 1376 | 480 | 6064 | 1072 | 1072 | 2288 | 2928 | 1360 | 1104 | 3504 | 1072 | 416 | 1152 | 960 |
| window_order | 6336 | 0 | 2752 | 960 | 6992 | 1152 | 1152 | 2672 | 3440 | 1424 | 1152 | 3760 | 1152 | 448 | 2304 | 1920 |
| window_frame | 6384 | 0 | 2064 | 720 | 6192 | 1536 | 1536 | 2784 | 3680 | 1440 | 1072 | 3040 | 1536 | 384 | 1728 | 1440 |
| named_window | 15280 | 0 | 4128 | 1440 | 16384 | 1936 | 1936 | 4480 | 5888 | 2000 | 1696 | 6912 | 0 | 880 | 3456 | 2880 |
| having | 14848 | 0 | 3440 | 1200 | 15088 | 1664 | 1664 | 3296 | 4320 | 1536 | 1168 | 4768 | 0 | 448 | 2880 | 2400 |
| group_by | 13664 | 0 | 2752 | 960 | 14320 | 1664 | 1664 | 3280 | 4304 | 1632 | 1328 | 5488 | 0 | 592 | 2304 | 1920 |
| order_by | 14752 | 0 | 3440 | 1200 | 14816 | 1152 | 1152 | 2928 | 3824 | 1440 | 1184 | 4144 | 0 | 480 | 2880 | 2400 |
| limit | 13632 | 0 | 2752 | 960 | 13104 | 1200 | 1200 | 2480 | 3248 | 1248 | 960 | 3152 | 0 | 352 | 2304 | 1920 |
| join_on_in | 18240 | 0 | 4816 | 1680 | 20656 | 1936 | 1936 | 4896 | 6432 | 2208 | 1840 | 8385 | 0 | 928 | 4032 | 3360 |
| union_brackets | 6576 | 0 | 2064 | 720 | 11936 | 192 | 192 | 1376 | 1888 | 528 | 480 | 1520 | 0 | 336 | 1728 | 1440 |
| query_brackets | 6272 | 143 | 1376 | 480 | 3536 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1152 | 960 |
| query_limit | 6272 | 143 | 1376 | 480 | 5600 | 368 | 368 | 816 | 1072 | 256 | 192 | 944 | 384 | 144 | 1152 | 960 |
| colon_cast | 0 | 72 | 688 | 240 | 3472 | 896 | 896 | 1184 | 1440 | 928 | 704 | 2208 | 896 | 144 | 576 | 480 |
| qualify_in | 15312 | 0 | 3440 | 1200 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2880 | 2400 |
