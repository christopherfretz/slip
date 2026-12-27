# WP-776, the target of a namespace alias: where the rework stands

Start from `wip/776-state` c0827d96e5a19009e79cce24c58e9ddc7ecfa88f, not from the head of the pull request #494
(55a70d82f11ea0891fb93f79a6cc402a3f207e78). It is that head and two commits of rework, in 19 files.

## Files

- `programs.py`: 59 programs, and a runner for the three modes. Each program has an unrelated header and unit beside it (`o.h`, `c.cpp`) with
  three movers, so a run that is lost as a whole shows. It takes the binaries and the output directory from `SLIP_NEW`, `SLIP_MAIN` and
  `ALIAS_WORK`.
- `values.py`: the same programs at C++20 and C++23. It builds source and image with g++ 13 and clang++ 19 and compares what they return.

```
export ALIAS_WORK=<a directory for output> SLIP_NEW=<slip of this branch> SLIP_MAIN=<slip of main>
python3 programs.py main,new unseen empty   # movers and stop reasons
python3 values.py                           # values of all programs
```

Checked without a `slip`: every program returns 7 before the move, with g++ 13 and clang++ 19 at C++20 and C++23. With a stand-in for `slip` that only renames,
`values.py` compares the values, and it reports an image with a wrong value and one that does not build. The two scripts have not been run with a
real `slip` in this form; the figures below come from the runner that they were made from.

## Reported, to be repeated

Movers with a `slip` of the rework, database `clang++-19` (level 19), C++20, as engine / ladders / ordinary:

| Programs | Rework | Main |
|---|---|---|
| `unseen`, `empty`: an alias in a header that one unit cannot follow | 3/3/3 | 3 |
| `inline`: the target leaves out an inline namespace | 4/4/3 | 3 |
| a specialization of each kind, through an alias and with its plain name; `dirspec`, `diralias`, `chain`, `halias`, `dq`, `pmem2`, `spdecl` | 5/5/5 | an internal error, or 3 |
| `smem` | 4 | |
| `smem2` | 5 | |
| `uq`: the name leads through a using-declaration | 3/3/3 | |
| `f3`: an alias declared again in a second header | 3/3/3 | |
| `f5`: a directive through an alias in a moved opening | 0/0/3 | the same |
| `f13`: a directive that brings a namespace of the destination, no alias | 0/3/3 | |
| the wrong twins (names with `w` and `v` in front) | 3 | |
| `mtarget`, `mbody`, `ldir`, `early` | engine 5, before the rework 3 | |
| `oline`, `oone` | engine 4, before the rework 3 | |
| `depend` | engine 3, as before the rework | |

These count what moves. They do not say that the values are right: `values.py` has not been run over all programs.

## Mutants

Each is one edit at a line of 55a70d82f1; the lines have moved on this branch. "Test here" was written to fail under the mutant. **None has been run
against its mutant on this branch**, and the last three tests have never been run at all.

| Mutant | Edit | Test here |
|---|---|---|
| M12 | `slip_reduce/src/aliases.rs:118`: extend `targets` only when `first == lo` | `a_redeclaration_with_another_target_keeps_the_alias` |
| M14 | `aliases.rs:120`: take `reached_unkeyed` only when `first == lo` | `a_keyless_use_behind_a_redeclaration_keeps_the_alias` |
| M18 | `aliases.rs:91`: leave `scope` out of the key | `one_name_in_two_namespaces_is_two_aliases` |
| M19 | `aliases.rs:99`: `max` for `min` | `a_line_joins_the_least_first_line` |
| M34 | `slip_refactor/src/relocate/requalify/rows.rs:1845`: drop the branch `else if self.through_turned_alias(d, cx)` | `alias_holds::a_directive_through_a_chain_in_a_function_that_stays_writes_the_names` |
| M38 | `requalify/claims.rs:2877`: never take `if let Some(subjects) = classifier.alias_subjects(id)` | `alias_holds::a_refused_alias_target_holds_its_own_unit_only` |
| M43 | `requalify/spell.rs:1106`: `let prefix = components.len();` | `alias_holds::an_alias_of_an_inline_namespace_moves` |
| M72 | `slip_cli/src/verify_job.rs:1915`: always `Some` | `verify::an_alias_line_that_the_image_drops_or_puts_elsewhere_is_refused` (never run) |
| M83 | `slip_model/src/formats/by_outcome.rs:136`: drop `b.waived.len() != clear_rows` | `by_outcome::a_section_of_a_cleared_alias_has_no_other_waived_row` (never run) |
| M89 | `slip_verify/src/run.rs:514`: drop the comparison of `NOMINATIONS_COUNTER` | one more assertion in `run::a_cleared_alias_accounts_for_one_change_of_the_shard` (never run) |
| M63 | `slip_digest/src/ns_refs.rs:1455`: keep the list | no test: a comment at the line says why no pair of programs needs it |
| M70 | `verify_job.rs:1907`: drop `before` from the chain | no test: the same |

Two mutants of the rework's own cures are still to be written: one for the unit that a refuted alias holds, one for the edit that has a specialization as
its subject.

## Next

1. `values.py` over all programs, first of all. An image marked WRONG stops the work until it is understood.
2. The touched test binaries, then the mutants above, then the two new ones.
3. Tests of main whose expectation turns: `alias_targets.rs` is done, none is known among the tests with `alias_` in their name, and the other
   tests were not looked at.
4. `docs/wp/WP-776.md`: "Known limits" names tests that have another name or another end here, see below.
5. The text of the pull request, see below. Count the aliases that are declared in two files in LLVM and clang for the new limit.
6. One merge of main. A trial merge with ab600b95b3 had one conflict, in `crates/slip_cli/src/migrate_run.rs`. It was not built.

## What the rework makes false in the text of the pull request

Edit the live text; there is no newer draft.

- "Nothing that moves on `main` is lost by it", about the alias that a unit sees with only an empty opening. It was false at the head of the pull
  request, where the engine lost the whole run. On this branch only the unit that the alias holds stays.
- "Nothing is published there by the judged control", over the known limits. On this branch that holds for the dependent use of both sides alone. A
  target or a whole alias written by a macro, `using namespace L;` with a part that stays, an alias in front of the new namespace, and the
  empty opening each keep one unit, and the rest is published.
- "One alias line names an owned namespace that moves in one unit and another one in a second unit": the engine moves 1 of 2 there too.
- New limits to name, each pinned in `alias_holds.rs`: an alias declared again in another file, a directive through an alias in a moved opening, a
  directive that brings a namespace of the destination, and a specialization named through a using-declaration.
- New behaviour to name: a specialization outside its namespace moves by the edit that respells its name, and one that no edit writes stays with the
  pin class `unwritten_name` (`spec/harness.md`).
