small cases at main b5deb466a40239f7469664d1db4eab27dd15b51c (A) and with 5 branches merged, unreviewed (B), GCC 13.3.0, glibc 2.41: run 148 of 148; A: GONE 53, still failing 8, published as before 83, CHANGED 4, NEW FAILURE 0, WRONG IMAGE 0, TIMEOUT 0; B: GONE 55, still failing 6, published as before 83, CHANGED 4, NEW FAILURE 0, WRONG IMAGE 0, TIMEOUT 0; by cause on A / B: B15 part / part, B4 gone / gone, B5 gone / gone, B3 (p82) gone / gone, B17 (p81) published as before / published as before, B16 left / left, C1 left / left, B8 part / part, B7 left / gone, B6 gone / gone, B19 (p43) left / gone, B20 gone / gone, B23 published as before / published as before; C: B15 part, B16 left

How to read it. `judgments` is `judge_rounds` of `out/summary.json`; `moved` is `movers / (movers + stayers)` of its `stayer_census`. The first item is that of `out/rounds/conflicts.txt`; `step y: stay / 1` means it proposes one line, of the kind `stay`.
B is UNREVIEWED, every figure of it. It is A with these branches, in this order:

- merged: pin move (WP-1100) `d7c1768bb`, front end `4e74e6cc8` in place of A's `b8bfcb5d3`; WP-1076 `632b8d165`; WP-1107 `506620ef0`; WP-1106 `1c79f622e`; WP-1104 `d26866187`;
- left out: WP-1105 `7d1d745fc`. It conflicts with WP-1107 in one test file, `crates/slip_cli/tests/migrate_run.rs`, and merges alone into main without a conflict. It is measured by itself as C (main and WP-1105 only, unreviewed), on the B15 and B16 cases.

Every published image was applied to a copy and given to `g++ -fsyntax-only` at the case's standard. Beyond that, each case that links was run before and after, and exit code and output were compared.


## B15

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B | C (unreviewed) | C: first item | C |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `p57` | gap spelling sema_undeclared_var_use at macro line 2 | 0 / 17 / 1 / 1/1 | none | **GONE** | 0 / 17 / 1 / 1/1 | none | **GONE** | same | 0 / 17 / 1 / 1/1 | none | **GONE** |
| `p57b` | published, 16 lines | 0 / 16 / 1 / 1/1 | none | SAME | 0 / 16 / 1 / 1/1 | none | SAME | same | 0 / 16 / 1 / 1/1 | none | SAME |
| `p57c` | gap spelling sema_undeclared_var_use, macro line 3 | 0 / 15 / 1 / 1/1 | none | **GONE** | 0 / 15 / 1 / 1/1 | none | **GONE** | same | 0 / 15 / 1 / 1/1 | none | **GONE** |
| `p57d` | published, 14 lines | 0 / 14 / 1 / 1/1 | none | SAME | 0 / 14 / 1 / 1/1 | none | SAME | same | 0 / 14 / 1 / 1/1 | none | SAME |
| `p57e` | published, 14 lines | 0 / 14 / 1 / 1/1 | none | SAME | 0 / 14 / 1 / 1/1 | none | SAME | same | 0 / 14 / 1 / 1/1 | none | SAME |
| `p57f` | published, 15 lines | 0 / 15 / 1 / 1/1 | none | SAME | 0 / 15 / 1 / 1/1 | none | SAME | same | 0 / 15 / 1 / 1/1 | none | SAME |
| `p57g` | published, 15 lines | 0 / 15 / 1 / 1/1 | none | SAME | 0 / 15 / 1 / 1/1 | none | SAME | same | 0 / 15 / 1 / 1/1 | none | SAME |
| `p47g` | gap spelling sema_undeclared_var_use, macro body | 1 / 0 / 1 / 0/3 | `gap spelling (sema_undeclared_var_use)` use of undeclared identifier 'legacy'; step n | SAME | 1 / 0 / 1 / 0/3 | `gap spelling (sema_undeclared_var_use)` use of undeclared identifier 'legacy'; step n | SAME | same | 1 / 0 / 1 / 0/3 | `gap spelling (sema_undeclared_var_use)` use of undeclared identifier 'legacy'; step n | SAME |

Left: `p47g`.

- Place: `src/base.h:6`, column 1, the return type of the function that the body declares.
- What is printed: `gap spelling (sema_undeclared_var_use)`, `use of undeclared identifier 'legacy'`, no step; counter `m4.rq.refused.spell_rejected`; the unit's reasons are `rq_unemitted`, `spell_rejected`, `verify_rejected`; one `reroot` was proposed and dropped (`rq_dropped`).
- The refusing word is the tool's own: it refused its spelling (`spell_rejected`), and the front end only reports the old name that was left. `p57` and `p57c` have the same column but a name in an expression, and publish.
- **B15 is wider than these rows show.** In `p57` to `p57g` the macro is used outside the moving namespace; in `p47g` inside it. The seven were run again with one change, the use moved into the moving namespace, on A, B and C, with the same end on all three: `p57`, `p57c`, `p57e`, `p57f`, `p57g` FAIL (exit 1, no patch, `gap spelling (sema_undeclared_var_use)`, `spell_rejected`, the `reroot` dropped); only `p57b` and `p57d` publish. So main's first cure holds for a use outside, and neither it nor WP-1105 covers a use inside.
- There the column is not the cause: `p57e` is on one line, `p57f` is indented and `p57g` has a cast before the name, and all three fail.
- `p47g` itself, varied on A: it publishes with two blanks or a keyword before the name on its line; it still fails with that keyword on the line above, without the paste, without the macro's parameter, and with the name in an expression instead. So column 1 matters in that shape, and not in the five above.
- Which check inside `spell_rejected` refuses is not printed and was not found in the time given. These reruns are extra and are not in the counts of the first line.
- C (WP-1105 alone) adds nothing here: all eight rows are those of A, `p47g` with the same refusal.

## B4

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p73` | gap proof digest_unknown, RefersToUnkeyable(Unsupported) | 0 / 13 / 1 / 2/2 | none | **GONE** | 0 / 13 / 1 / 2/2 | none | **GONE** | same |
| `p73b` | published, 13 lines | 0 / 13 / 1 / 2/2 | none | SAME | 0 / 13 / 1 / 2/2 | none | SAME | same |
| `p73c` | gap proof digest_unknown, RefersToUnkeyable(Unsupported) | 0 / 13 / 1 / 2/2 | none | **GONE** | 0 / 13 / 1 / 2/2 | none | **GONE** | same |
| `p73d` | published, 13 lines | 0 / 13 / 1 / 2/2 | none | SAME | 0 / 13 / 1 / 2/2 | none | SAME | same |
| `p73e` | gap proof digest_unknown, RefersToUnkeyable(Unsupported) | 0 / 13 / 1 / 2/2 | none | **GONE** | 0 / 13 / 1 / 2/2 | none | **GONE** | same |

## B5

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p75` | gap proof digest_different, position only | 0 / 17 / 1 / 1/1 | none | **GONE** | 0 / 17 / 1 / 1/1 | none | **GONE** | same |
| `p75b` | gap proof digest_different, position only | 0 / 14 / 1 / 1/1 | none | **GONE** | 0 / 14 / 1 / 1/1 | none | **GONE** | same |
| `p75c` | gap proof digest_different, position only | 0 / 16 / 1 / 1/1 | none | **GONE** | 0 / 16 / 1 / 1/1 | none | **GONE** | same |

## B3

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p82` | gap proof digest_unknown, StayInUnnamedNamespace | 0 / 11 / 1 / 1/1 | none | **GONE** | 0 / 11 / 1 / 1/1 | none | **GONE** | same |
| `p82b` | published, 11 lines | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p80` | published, 20 lines | 0 / 20 / 1 / 2/2 | none | SAME | 0 / 20 / 1 / 2/2 | none | SAME | same |
| `p46` | gap proof digest_unknown, StayInUnnamedNamespace | 0 / 11 / 1 / 1/1 | none | **GONE** | 0 / 11 / 1 / 1/1 | none | **GONE** | same |
| `p46b` | gap proof digest_unknown, StayInUnnamedNamespace | 0 / 11 / 1 / 1/1 | none | **GONE** | 0 / 11 / 1 / 1/1 | none | **GONE** | same |
| `p46c` | published, 11 lines | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p46d` | published, 11 lines | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p46e` | gap proof digest_unknown, StayInUnnamedNamespace | 0 / 10 / 1 / 1/3 | none | **GONE** | 0 / 10 / 1 / 1/3 | none | **GONE** | same |
| `p46f` | gap spelling sema_undeclared_var_use, helper unseen | 0 / 11 / 1 / 2/2 | none | **GONE** | 0 / 11 / 1 / 2/2 | none | **GONE** | same |
| `p48l` | gap proof digest_unknown, StayInUnnamedNamespace | 0 / 8 / 1 / 1/1 | none | **GONE** | 0 / 8 / 1 / 1/1 | none | **GONE** | same |
| `p41c` | StayInUnnamedNamespace, and opening_not_written | 0 / 34 / 1 / 3/3 | none | **GONE** | 0 / 34 / 1 / 3/3 | none | **GONE** | same |

Nothing is left. `p46e` publishes but moves 1 of 3: the function and the unnamed-namespace member inside the opening that a read-only macro writes stay by the tool's own rule `S1g:unwritable_opening`. `p47e` moves 1 of 9 and `p74b` 1 of 3 because of their `stay` policies.

## B17

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p81` | published, 27 lines | 0 / 27 / 1 / 2/2 | none | SAME | 0 / 27 / 1 / 2/2 | none | SAME | same |
| `p50` | gap spelling sema_undeclared_var_use, alias target | 0 / 19 / 1 / 1/1 | none | **GONE** | 0 / 19 / 1 / 1/1 | none | **GONE** | same |
| `p50b` | gap spelling sema_undeclared_var_use, alias target | 0 / 15 / 1 / 1/1 | none | **GONE** | 0 / 15 / 1 / 1/1 | none | **GONE** | same |
| `p50c` | gap spelling sema_undeclared_var_use, alias target | 0 / 15 / 1 / 2/2 | none | **GONE** | 0 / 15 / 1 / 2/2 | none | **GONE** | same |
| `p36h` | gap spelling parse_expected_namespace_name, alias left | 0 / 19 / 1 / 2/2 | none | **GONE** | 0 / 19 / 1 / 2/2 | none | **GONE** | same |

## B16

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B | C (unreviewed) | C: first item | C |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `p52` | gap spelling sema_no_member, head split | 1 / 0 / 2 / 0/3 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | 1 / 0 / 2 / 0/3 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | same | 1 / 0 / 2 / 0/3 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME |
| `p52b` | published, 21 lines | 0 / 21 / 1 / 2/3 | none | SAME | 0 / 21 / 1 / 2/3 | none | SAME | same | 0 / 21 / 1 / 2/3 | none | SAME |
| `p52c` | gap spelling sema_no_member, head split | 1 / 0 / 2 / 0/3 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | 1 / 0 / 2 / 0/3 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME | same | 1 / 0 / 2 / 0/3 | `gap spelling (sema_no_member)` no member named '…' in namespace '…'; step y: stay / 1; 3 items | SAME |

Left: `p52`, `p52c` (`p52b`, the control, publishes).

- Place: `src/traits.h:8`, the template argument of the specialization; the head is in the body, the rest comes from the macro's argument.
- What is printed: `gap spelling (sema_no_member)`, `no member named '…' in namespace '…'`, one `stay` of the specialization; counters `m4.rq.refused.crossing` and `m4.rq.head.mixed_head`.
- The refusing word is the tool's own: a head that is not written in one place is no site to edit (`crossing`, `mixed_head`). The front end then reports the name that was left.
- C (WP-1105 alone) adds nothing here: the three rows are those of A.
- Function: `head_cause`, `crates/slip_refactor/src/relocate/requalify/claims.rs:3573`.

## C1

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p83` | conflict collision/binding denotes_other | 1 / 0 / 2 / 0/3 | `conflict collision/binding (denotes_other)` the name is bound to another entity step y: rename, stay / 2; 2 items | SAME | 1 / 0 / 2 / 0/3 | `conflict collision/binding (denotes_other)` the name is bound to another entity step y: rename, stay / 2; 2 items | SAME | same |
| `p83b` | published, 20 lines | 0 / 20 / 1 / 2/3 | none | SAME | 0 / 20 / 1 / 2/3 | none | SAME | same |

Left: `p83`, as expected: a real collision, not a gap (`p83b`, with the `stay`, publishes).

- Place: `src/mock.h:5:38`, the use; the forward declaration is at `src/mock.h:4:23`.
- What is printed: `conflict collision/binding (denotes_other)`, steps `rename` and `stay`. New against the older tool: a second item, `conflict collision/declaration (digest_unknown), looked past`, with the front end's `DestinationCollision OneEntity(ClassOrEnum)`.
- The refusing words are the front end's: what the name denotes in the image, and `DestinationCollision`.

## B8

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p72` | gap proof Changed, one function | 1 / 0 / 1 / 0/2 | `gap proof (digest_different)` the outcome digest is different: 3 live row(s) are not equal, first function `…`; step y: stay / 1 | **CHANGED** | 1 / 0 / 1 / 0/2 | `gap proof (digest_different)` the outcome digest is different: 3 live row(s) are not equal, first function `…`; step y: stay / 1 | **CHANGED** | same |
| `p72b` | published, 14 lines | 0 / 14 / 1 / 1/2 | none | SAME | 0 / 14 / 1 / 1/2 | none | SAME | same |
| `p72c` | published, 15 lines | 0 / 15 / 1 / 2/2 | none | SAME | 0 / 15 / 1 / 2/2 | none | SAME | same |
| `p72d` | gap proof digest_unknown, SymbolNameString | 0 / 15 / 1 / 2/2 | none | **GONE** | 0 / 15 / 1 / 2/2 | none | **GONE** | same |

Left: `p72` (`p72d` publishes now).

- Place: `src/a.cpp:13`, the macro call; the macro makes a string of the read-only type's name.
- What is printed: `gap proof (digest_different)`, 3 live rows not equal: the calling function and two instances of the stream template, `char[50]` against `char[40]`; the records say `Changed`; one `stay` of the function. The older tool gave `gap proof (Changed)`: hence CHANGED, but the cause is the same.
- The refusing word is the tool's own comparison of the two outcomes: the front end gave both digests. The longer spelling changes the literal's length, and with it a template argument, so this is a real difference of types and not only of text.
- Rule for a stringized text that is accepted: `crates/slip_digest/src/relax_str.rs`; `p72c`, where the literal goes to a plain function, passes.

## B7

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p76` | digest_unknown, InvalidRetainedSpecialization | 1 / 0 / 1 / 0/1 | `gap proof (digest_unknown)` InvalidRetainedSpecialization; step n | SAME | 0 / 12 / 1 / 1/1 | none | **GONE** | **differs**: not told by runs; the refusal on A is the front end's and only WP-1100 changes the front end, so most likely that |
| `p76b` | published, 12 lines | 0 / 12 / 1 / 1/1 | none | SAME | 0 / 12 / 1 / 1/1 | none | SAME | same |

Nothing is left on B. On A `p76` is left.

- Place: `src/a.cpp:6`, the call of a read-only macro that specializes a template of an unnamed namespace for a moving class.
- What A prints: `gap proof (digest_unknown)`, `InvalidRetainedSpecialization` of the specialization, no step, "a gap of the tool (front end)".
- The refusing word on A is the front end's, its answer to the move of the plan: `kiln/crates/kiln_sema/src/bmi_ast/inst/identity/movement.rs:212` at A's pin.

## B6

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p74` | digest_unknown, RefersToUnkeyable(UnnamedClass) | 0 / 11 / 1 / 3/3 | none | **GONE** | 0 / 11 / 1 / 3/3 | none | **GONE** | same |
| `p74b` | digest_unknown, RefersToUnkeyable(UnnamedClass) | 0 / 13 / 1 / 1/3 | none | **GONE** | 0 / 13 / 1 / 1/3 | none | **GONE** | same |

## B18 / B19

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p43` | gap spelling parse_expected_namespace_name, directive | 1 / 0 / 1 / 0/1 | `gap spelling (parse_expected_namespace_name)` expected namespace name; step n | SAME | 0 / 21 / 2 / 1/1 | none | **GONE** | **differs**: not told by runs; the text of WP-1076 describes this very shape, so most likely that |
| `p43b` | published, 18 lines | 0 / 18 / 1 / 1/1 | none | SAME | 0 / 18 / 1 / 1/1 | none | SAME | same |
| `p43c` | published, 19 lines | 0 / 19 / 1 / 1/2 | none | SAME | 0 / 19 / 1 / 1/2 | none | SAME | same |
| `p43e` | published, 26 lines | 0 / 21 / 1 / 1/2 | none | SAME | 0 / 21 / 1 / 1/2 | none | SAME | same |
| `p43f` | gap spelling opening_not_written, unkeyed_unit | 0 / 40 / 1 / 2/2 | none | **GONE** | 0 / 40 / 1 / 2/2 | none | **GONE** | same |
| `p43g` | sema_no_member, and opening_not_written | 0 / 40 / 1 / 2/2 | none | **GONE** | 0 / 40 / 1 / 2/2 | none | **GONE** | same |

Nothing is left on B. On A `p43` (B19) is left; B18 (`p43f`, `p43g`) publishes on both.

- Place: `src/a.cpp:4:21`, a using-directive at block scope that names the old root, all of which moves.
- What A prints: `gap spelling (parse_expected_namespace_name)`, `expected namespace name`, no step. The alias on line 6 is respelled in the rejected image; the directive is not.
- The front end only reports the image; the origin is the tool's own: it kept a directive whose namespace no longer exists, because the moving member is declared in a nested namespace and not directly in the old root (`decide`, `crates/slip_reduce/src/directives.rs:337`).

## B20 / B22

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p53` | gap spelling sema_undeclared_var_use, dependent call | 0 / 11 / 2 / 1/1 | none | **GONE** | 0 / 11 / 2 / 1/1 | none | **GONE** | same |
| `p53b` | published, 11 lines | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p37` | gap spelling sema_undeclared_var_use, dependent call | 0 / 12 / 2 / 1/1 | none | **GONE** | 0 / 12 / 2 / 1/1 | none | **GONE** | same |
| `p37c` | published, 16 lines (older tool) | 0 / 16 / 1 / 1/1 | none | SAME | 0 / 16 / 1 / 1/1 | none | SAME | same |

## B23

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p84` | published, 22 lines, 2 judgments | 0 / 22 / 2 / 4/4 | none | SAME | 0 / 22 / 2 / 4/4 | none | SAME | same |

## B9

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p41` | gap spelling opening_not_written, unkeyed_unit | 0 / 21 / 1 / 1/1 | none | **GONE** | 0 / 21 / 1 / 1/1 | none | **GONE** | same |
| `p41b` | published, 21 lines | 0 / 21 / 1 / 1/1 | none | SAME | 0 / 21 / 1 / 1/1 | none | SAME | same |

## B10

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p47` | two gaps opening_not_written, macro_body | 0 / 26 / 1 / 8/8 | none | **GONE** | 0 / 26 / 1 / 8/8 | none | **GONE** | same |
| `p47b` | exit 0, nothing to publish | 0 / 0 / 1 / 0/8 | none | SAME | 0 / 0 / 1 / 0/8 | none | SAME | same |
| `p47c` | opening_not_written, and sema_unknown_typename | 0 / 26 / 1 / 8/8 | none | **GONE** | 0 / 26 / 1 / 8/8 | none | **GONE** | same |
| `p47d` | published, 26 lines | 0 / 26 / 1 / 8/8 | none | SAME | 0 / 26 / 1 / 8/8 | none | SAME | same |
| `p47e` | gap proof digest_unknown, StayInUnnamedNamespace | 0 / 19 / 1 / 1/9 | none | **GONE** | 0 / 19 / 1 / 1/9 | none | **GONE** | same |
| `p47f` | StayInUnnamedNamespace, and two opening_not_written | 0 / 33 / 1 / 9/9 | none | **GONE** | 0 / 33 / 1 / 9/9 | none | **GONE** | same |
| `p30` | exit 0, nothing to publish | 0 / 17 / 1 / 4/4 | none | **GONE** | 0 / 17 / 1 / 4/4 | none | **GONE** | same |

## B11

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p48` | gap spelling opening_not_written, stay_not_honoured | 0 / 24 / 1 / 3/3 | none | **GONE** | 0 / 24 / 1 / 3/3 | none | **GONE** | same |
| `p48b` | gap spelling sema_undeclared_var_use, helper unseen | 0 / 24 / 1 / 2/2 | none | **GONE** | 0 / 24 / 1 / 2/2 | none | **GONE** | same |
| `p48c` | published, 24 lines | 0 / 24 / 1 / 3/3 | none | SAME | 0 / 24 / 1 / 3/3 | none | SAME | same |
| `p48d` | gap spelling sema_undeclared_var_use, no step | 0 / 24 / 1 / 3/3 | none | **GONE** | 0 / 24 / 1 / 3/3 | none | **GONE** | same |
| `p48e` | published, 24 lines | 0 / 24 / 1 / 3/3 | none | SAME | 0 / 24 / 1 / 3/3 | none | SAME | same |
| `p48f` | published, 25 lines | 0 / 25 / 1 / 4/4 | none | SAME | 0 / 25 / 1 / 4/4 | none | SAME | same |
| `p48g` | published, 25 lines | 0 / 25 / 1 / 5/5 | none | SAME | 0 / 25 / 1 / 5/5 | none | SAME | same |
| `p48j` | StayInUnnamedNamespace, and opening_not_written | 0 / 27 / 1 / 4/4 | none | **GONE** | 0 / 27 / 1 / 4/4 | none | **GONE** | same |
| `p48k` | gap proof digest_unknown, StayInUnnamedNamespace | 1 / 0 / 1 / 0/4 | `gap spelling (sema_undeclared_var_use)` use of undeclared identifier '…'; step n | **CHANGED** | 1 / 0 / 1 / 0/4 | `gap spelling (sema_undeclared_var_use)` use of undeclared identifier '…'; step n | **CHANGED** | same |

Left: `p48k`, and only under its policy `stay` of the class; `p48j`, the same program without the policy, publishes.

- Place: `ro/topic.h:7:28`, used at `src/a.cpp:8:28`.
- What is printed: `gap spelling (sema_undeclared_var_use)`, `use of undeclared identifier '…'` (an enumerator that the macro writes), no step; counter `m4.rq.refused.macro_body`. The older tool stopped at `StayInUnnamedNamespace`, which is gone: hence CHANGED.
- The origin is the tool's own opening: it splits the namespace, the read-only macro's unnamed namespace lands in the new root, and the staying member, now in the old root, cannot see it. The front end only reports that.

## B12

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p48h` | gap spelling opening_not_written, stay_not_honoured | 0 / 20 / 1 / 3/3 | none | **GONE** | 0 / 20 / 1 / 3/3 | none | **GONE** | same |
| `p48i` | gap spelling opening_not_written, stay_not_honoured | 0 / 19 / 1 / 3/3 | none | **GONE** | 0 / 19 / 1 / 3/3 | none | **GONE** | same |

## B14

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p35` | gap spelling sema_undeclared_var_use, macro beside | 0 / 15 / 1 / 2/2 | none | **GONE** | 0 / 15 / 1 / 2/2 | none | **GONE** | same |
| `p35b` | published, 14 lines | 0 / 14 / 1 / 2/2 | none | SAME | 0 / 14 / 1 / 2/2 | none | SAME | same |

## B1

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p42` | published, 20 lines, 2 judgments | 0 / 20 / 2 / 1/1 | none | SAME | 0 / 20 / 2 / 1/1 | none | SAME | same |
| `p44` | published, 13 lines, 2 judgments | 0 / 13 / 2 / 1/1 | none | SAME | 0 / 13 / 2 / 1/1 | none | SAME | same |
| `p51` | published, 20 lines, 2 judgments | 0 / 22 / 1 / 2/2 | none | SAME | 0 / 22 / 1 / 2/2 | none | SAME | same |
| `p58` | published, 23 lines, 2 judgments | 0 / 23 / 2 / 1/2 | none | SAME | 0 / 23 / 2 / 1/2 | none | SAME | same |

## B2

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p45` | gap proof digest_unknown, SymbolNameString | 0 / 13 / 1 / 2/2 | none | **GONE** | 0 / 13 / 1 / 2/2 | none | **GONE** | same |
| `p45b` | published, 13 lines | 0 / 13 / 1 / 2/2 | none | SAME | 0 / 13 / 1 / 2/2 | none | SAME | same |
| `p45c` | published, 13 lines | 0 / 13 / 1 / 2/2 | none | SAME | 0 / 13 / 1 / 2/2 | none | SAME | same |
| `p45d` | published, 12 lines | 0 / 12 / 1 / 2/2 | none | SAME | 0 / 12 / 1 / 2/2 | none | SAME | same |
| `p45e` | published, 13 lines | 0 / 13 / 1 / 2/2 | none | SAME | 0 / 13 / 1 / 2/2 | none | SAME | same |
| `p45f` | published, 13 lines | 0 / 13 / 1 / 2/2 | none | SAME | 0 / 13 / 1 / 2/2 | none | SAME | same |
| `p45g` | published, 11 lines (flag given) | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p39` | gap proof digest_unknown, SymbolNameString | 0 / 11 / 1 / 1/1 | none | **GONE** | 0 / 11 / 1 / 1/1 | none | **GONE** | same |
| `p39b` | gap proof digest_unknown, SymbolNameString | 0 / 11 / 1 / 1/1 | none | **GONE** | 0 / 11 / 1 / 1/1 | none | **GONE** | same |
| `p39c` | published, 11 lines | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |

## OPEN

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p49` | published, 34 lines | 0 / 34 / 1 / 2/3 | none | SAME | 0 / 34 / 1 / 2/3 | none | SAME | same |
| `p49b` | published, 37 lines | 0 / 37 / 1 / 2/3 | none | SAME | 0 / 37 / 1 / 2/3 | none | SAME | same |
| `p54` | published, 23 lines, digest overrules | 0 / 23 / 1 / 2/2 | none | SAME | 0 / 23 / 1 / 2/2 | none | SAME | same |
| `p56` | published, 16 lines | 0 / 16 / 1 / 1/1 | none | SAME | 0 / 16 / 1 / 1/1 | none | SAME | same |
| `p58b` | published, 21 lines, 2 judgments | 0 / 21 / 2 / 1/1 | none | SAME | 0 / 21 / 2 / 1/1 | none | SAME | same |
| `p59` | published, 12 lines | 0 / 12 / 1 / 1/1 | none | SAME | 0 / 12 / 1 / 1/1 | none | SAME | same |
| `p59b` | published, 24 lines | 0 / 24 / 1 / 2/2 | none | SAME | 0 / 24 / 1 / 2/2 | none | SAME | same |

## LIST

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p70` | published, 15 lines, waived | 0 / 15 / 1 / 1/1 | none | SAME | 0 / 15 / 1 / 1/1 | none | SAME | same |
| `p70b` | gap proof Changed, one member | 0 / 15 / 1 / 1/1 | none | **GONE** | 0 / 15 / 1 / 1/1 | none | **GONE** | same |
| `p70c` | gap proof digest_unknown, SymbolNameString | 0 / 22 / 1 / 1/2 | none | **GONE** | 0 / 22 / 1 / 1/2 | none | **GONE** | same |
| `p71` | published, 17 lines | 0 / 17 / 1 / 1/1 | none | SAME | 0 / 17 / 1 / 1/1 | none | SAME | same |
| `p71b` | gap proof Changed, Added, Removed | 0 / 17 / 1 / 1/1 | none | **GONE** | 0 / 17 / 1 / 1/1 | none | **GONE** | same |
| `p38` | conflict change/name_text, one row | 1 / 0 / 1 / 0/1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class, stay / 2 | SAME | 1 / 0 / 1 / 0/1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class, stay / 2 | SAME | same |
| `p38b` | published, 15 lines | 0 / 15 / 1 / 1/1 | none | SAME | 0 / 15 / 1 / 1/1 | none | SAME | same |
| `p38c` | conflict change/name_text, one row | 1 / 0 / 1 / 0/1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class, stay / 2 | SAME | 1 / 0 / 1 / 0/1 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class, stay / 2 | SAME | same |
| `p40` | published, 14 lines | 0 / 14 / 1 / 1/2 | none | SAME | 0 / 14 / 1 / 1/2 | none | SAME | same |
| `p40b` | published, 14 lines | 0 / 14 / 1 / 2/2 | none | SAME | 0 / 14 / 1 / 2/2 | none | SAME | same |

`p38` and `p38c` end as expected: a changed printed function name is a decision of the user (`waive-class name-text`), not a gap.

## other

| case | expected (older tool) | A: exit / patch lines / judgments / moved | A: first item | A | B (unreviewed): the same | B: first item | B | A against B |
|---|---|---|---|---|---|---|---|---|
| `p30b` | published, 32 lines (older tool) | 0 / 15 / 1 / 4/4 | none | SAME | 0 / 15 / 1 / 4/4 | none | SAME | same |
| `p30c` | fold_error, unnamed_scope (older tool) | 0 / 15 / 1 / 4/4 | none | **GONE** | 0 / 15 / 1 / 4/4 | none | **GONE** | same |
| `p30d` | fold_error, unnamed_scope (older tool) | 0 / 16 / 1 / 3/3 | none | **GONE** | 0 / 16 / 1 / 3/3 | none | **GONE** | same |
| `p30e` | fold_error, unnamed_scope (older tool) | 0 / 16 / 1 / 3/3 | none | **GONE** | 0 / 16 / 1 / 3/3 | none | **GONE** | same |
| `p30g` | published, 15 lines (older tool) | 0 / 15 / 1 / 3/3 | none | SAME | 0 / 15 / 1 / 3/3 | none | SAME | same |
| `p31` | fold_error, unit_unknown, stay-set (older tool) | 0 / 15 / 1 / 3/3 | none | **GONE** | 0 / 15 / 1 / 3/3 | none | **GONE** | same |
| `p31a` | published, 18 lines (older tool) | 0 / 15 / 1 / 2/2 | none | SAME | 0 / 15 / 1 / 2/2 | none | SAME | same |
| `p31c` | fold_error, unit_unknown, stay-set (older tool) | 0 / 15 / 1 / 3/3 | none | **GONE** | 0 / 15 / 1 / 3/3 | none | **GONE** | same |
| `p31d` | published, 15 lines (older tool) | 0 / 15 / 1 / 2/2 | none | SAME | 0 / 15 / 1 / 2/2 | none | SAME | same |
| `p31e` | fold_error, unit_unknown, stay-set (older tool) | 0 / 15 / 1 / 3/3 | none | **GONE** | 0 / 15 / 1 / 3/3 | none | **GONE** | same |
| `p31n` | published, 14 lines (older tool) | 0 / 14 / 1 / 2/2 | none | SAME | 0 / 14 / 1 / 2/2 | none | SAME | same |
| `p32` | fold_error, unit_unknown, deduction guide (older tool) | 0 / 20 / 1 / 2/2 | none | **GONE** | 0 / 20 / 1 / 2/2 | none | **GONE** | same |
| `p32b` | published, 20 lines (older tool) | 0 / 20 / 1 / 2/2 | none | SAME | 0 / 20 / 1 / 2/2 | none | SAME | same |
| `p32c` | fold_error, unit_unknown, deduction guide (older tool) | 0 / 16 / 1 / 4/4 | none | **GONE** | 0 / 16 / 1 / 4/4 | none | **GONE** | same |
| `p32d` | published, 20 lines (older tool) | 0 / 20 / 1 / 2/2 | none | SAME | 0 / 20 / 1 / 2/2 | none | SAME | same |
| `p33` | invalid shard, name over 4096 (older tool) | 1 / 0 / 1 / 0/18 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class / 1 | **CHANGED** | 1 / 0 / 1 / 0/18 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class / 1 | **CHANGED** | same |
| `p33b` | published, 18 lines (flag given) | 0 / 18 / 1 / 18/18 | none | SAME | 0 / 18 / 1 / 18/18 | none | SAME | same |
| `p33c` | template may have found something else | 1 / 0 / 1 / 0/18 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class / 1 | **CHANGED** | 1 / 0 / 1 / 0/18 | `conflict change/name_text (name_text)` 1 row(s) of the reader differ by a name's text alone; step y: waive-class / 1 | **CHANGED** | same |
| `p34` | published, 14 lines (older tool) | 0 / 14 / 1 / 1/1 | none | SAME | 0 / 14 / 1 / 1/1 | none | SAME | same |
| `p34b` | published, 13 lines (older tool) | 0 / 13 / 1 / 1/1 | none | SAME | 0 / 13 / 1 / 1/1 | none | SAME | same |
| `p34c` | published, 14 lines, C++17 (older tool) | 0 / 14 / 1 / 1/1 | none | SAME | 0 / 14 / 1 / 1/1 | none | SAME | same |
| `p34d` | published, 11 lines (older tool) | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p34e` | published, 11 lines (older tool) | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p34f` | published, 11 lines (older tool) | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p34g` | published, 11 lines (older tool) | 0 / 11 / 1 / 1/1 | none | SAME | 0 / 11 / 1 / 1/1 | none | SAME | same |
| `p36` | published, 14 lines (older tool) | 0 / 14 / 2 / 1/1 | none | SAME | 0 / 14 / 2 / 1/1 | none | SAME | same |
| `p36b` | published, 12 lines (older tool) | 0 / 12 / 1 / 1/1 | none | SAME | 0 / 12 / 1 / 1/1 | none | SAME | same |
| `p36c` | published, 16 lines (older tool) | 0 / 16 / 1 / 2/2 | none | SAME | 0 / 16 / 1 / 2/2 | none | SAME | same |
| `p36d` | published, 16 lines (older tool) | 0 / 16 / 1 / 2/2 | none | SAME | 0 / 16 / 1 / 2/2 | none | SAME | same |
| `p36e` | published, 15 lines (older tool) | 0 / 15 / 2 / 1/1 | none | SAME | 0 / 15 / 2 / 1/1 | none | SAME | same |
| `p36f` | published, 14 lines (older tool) | 0 / 14 / 1 / 2/2 | none | SAME | 0 / 14 / 1 / 2/2 | none | SAME | same |
| `p36g` | published, 20 lines (older tool) | 0 / 20 / 2 / 1/1 | none | SAME | 0 / 20 / 2 / 1/1 | none | SAME | same |
| `p36i` | published, 14 lines (older tool) | 0 / 14 / 2 / 1/2 | none | SAME | 0 / 14 / 2 / 1/2 | none | SAME | same |
| `p36j` | published, 14 lines (older tool) | 0 / 14 / 2 / 1/1 | none | SAME | 0 / 14 / 2 / 1/1 | none | SAME | same |
| `p36k` | published, 15 lines (older tool) | 0 / 15 / 1 / 1/1 | none | SAME | 0 / 15 / 1 / 1/1 | none | SAME | same |
| `p36l` | published, 13 lines (older tool) | 0 / 13 / 2 / 1/1 | none | SAME | 0 / 13 / 2 / 1/1 | none | SAME | same |
| `p36m` | published, 12 lines (older tool) | 0 / 12 / 1 / 2/2 | none | SAME | 0 / 12 / 1 / 2/2 | none | SAME | same |
| `p37b` | published, 12 lines (older tool) | 0 / 12 / 1 / 1/1 | none | SAME | 0 / 12 / 1 / 1/1 | none | SAME | same |
| `p51b` | published, 11 lines, 2 judgments | 0 / 22 / 1 / 2/2 | none | SAME | 0 / 22 / 1 / 2/2 | none | SAME | same |

`p33` and `p33c` no longer stop where they did (a shard too long; a template that may have found something else). They now stop at `conflict change/name_text`, with the step `waive-class name-text`, the same decision as `p38`; `p33b`, without the assertion text, publishes.

## Notes

- Rows marked `(older tool)` are from the table before the newest one. `p34c` was run at C++17, as its row says. Flags: `p38b` `-DNDEBUG`; `p33b` `-DBOOST_DISABLE_ASSERTS`; `p43e`, `p43f`, `p43g`, `p45g` `-D_GLIBCXX_GTHREAD_USE_WEAK=0`. For `p43f` and `p43g` the row does not name the flag itself, only its parent case does.
- Boost is 1.83 from the distribution, for `p33`, `p33b`, `p33c`, `p59`, `p59b` and `p80`. No case was skipped for it.
- The compiler is Debian's GCC 13.3.0, the older table's was 13.3.1. The stand-in text names no GCC 13 set-up; this is the one the recipe installs.
- A `GONE` counts a case that published nothing before and publishes now. `p30` is one: it ended with exit 0 and an empty patch before.
- Patch lengths that differ from the older table although the case published then too: `p43e` 21 (was 26), `p51` 22 (20), `p51b` 22 (11), `p30b` 15 (32), `p31a` 15 (18).
- No run tells which merged branch makes a difference: A against B is the only pair of builds for that (C has WP-1105 alone). Where a row names one, it is an inference from what the branch changes.
- The line numbers of product code are those of A.
- machine: AMD EPYC 9555P, 8 CPUs; builds A 9 minutes (beside another build), B 5, C 5; the 148 cases in 2 to 3 minutes, 4 at a time; the longest case 33 s.
