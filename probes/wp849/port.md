# WP-849, part 1: the "reach holds" rule on the stand-in's tool branch

Conditions: clang++ 19.1.7, clang level 19, libstdc++ 14.2.0-19, x86_64, closed world. The hand programs are C++20 (the tests also C++23), the stand-in is C++17.

- Base: `wip/818-bank` at `b2ec22a973c5`, front end `98e0a8b98a8b`. Nothing of main and no branch was merged.
- Ported from: `work/wp-819-reach-holds` at the tip `d219a65b608d`, all ten commits that are not on main, one by one and in their order.
- Product code of the port ends at `4fc755bada57`; what follows it on this branch is tests and probes. The tool of the run is built from it.
- Switch: `SLIP_TRIAL_REACH_HOLDS=1`. Any other value, or none, is off.

## Files resolved by hand

| file | what was chosen |
|---|---|
| `slip_cli/src/migrate_run/sweep/control/stay.rs` | Both sides. The branch folds a stay of `apart` units (`lookup_apart`) while it decides on it and does not fold it again; with the switch off that is still so. With the switch on every stay goes through the rule's loop, also one of `apart` units. The branch's `Step`, `doubts`, `original_text_judgments` and wide stay are as they were. |
| `slip_cli/src/migrate_run.rs` | The first-plan hold folds through the branch's `FoldInputs` instead of main's `options(&pins, ..)`. If the hold is taken, the plan's recorded inputs (`plan_inputs`) are those of the new fold: the branch replays a plan from them (`SLIP_TRIAL_ENGINE=best`). This one git merged without a conflict but it did not compile. |
| `slip_reduce/src/fold/physical.rs` | The `use` line only: the names of both sides. |
| `slip_cli/tests/migrate_run.rs` | The module line of `reach_holds` alone; the three other modules of that hunk are main's. |

`sweep/control.rs`, `reach.rs` and the two `xtask` files went in as they are.

## The check: hand programs, three tools

`port-check.tsv`, made by `scripts/port-check.sh`: the tool before the port (`base`), the port with the switch off, the port with it on.

- **Off equals base on 5 of 5 programs**: the same end, the same holds in the same plans, the same patch byte for byte.
- **On differs from off on 5 of 5.**

First program (`num`: `Num` stays by the friend tie, `operator-` is found only through it):

| | end | plans / judged | `operator-` |
|---|---|---|---|
| on | published, `other` moves, `Num`, `hash_value`, `operator-` stay | 1 / 1 | held in plan 1, `reach`, from `llvm::Num` |
| off | the same three stay, `other` moves | 2 / 2 | held in plan 2, `lookup_apart`, after a refuted image |

"On" is the end that the package file of the rule gives. "Off" is this branch's own and not main's (main: 0 of 4 move), because this branch already holds a function whose lookup an image broke.

One "on" end differs from the package file: `found` (its program 5 with the call unqualified). There nothing is held by the rule. Here the branch first keeps the class `Big` itself (`lookup_apart`, plan 2), and then the rule holds its three operators. 0 of 5 move with either.

## Tests

- `reach_holds.rs` is on the branch and compiles without a change. All 15 tests pass, after the ends **with the switch off** in it were set to this branch's (seven tests gave main's end). No end with the switch on was changed, but for `found` above.
- `slip_reduce`: `wp819_a_function_joins_the_group_when_every_bringer_of_a_row_stays` passes.
- The branch's own tests of stays and trials (`wp636`, `wp818`, 62 tests), switch unset: 45 pass and 17 fail (all `wp636`). The tool before the port fails the same 17 by name, so they are the branch's and not the port's. The rest of `migrate_run` was not run.

## The tree before the run

`source-changes.diff`: the two changes to the sources, and nothing else differs from the corpus. With them all 104 units parse (`parse-before.txt`) and `BasicTests` has 84 listed, 81 passed, 0 failed, 3 skipped (`basictests-before.txt`).
