# WP-799: hand-over from the author of the old version

Read this with the package's brief. Where the two differ, the brief wins, except where this file is more
specific about HOW to resolve a conflict. Nothing here was built on the new base.

## What exists

`wip/799-state` `2ceee576f568fcddda868316e0006af76c4d9137`: finished on its own OLD base (code, spec, docs,
tests; 97 files, 13 commits since `2233d5ea02`). It holds an old WP-794 (`c47f86e2d6`) and the first part of the
second judge's pull request. At its last product commit `88f91d2e25`: the checks pass, mutants 28 of 28 caught, 68
of 68 in the touched `migrate_run` modules.

## What to build on

`work/wp-794-equal-rows` (it holds the second judge's head `9eb6b1a1ce`). Not `main` alone: `main` has neither.
A trial merge (nothing built) gave 66 conflicts. Most are test files that build a shard and conflict only
because each side adds one field: keep `differing_rows: None` AND `symbols: None`, by a script, then
`cargo check --all-targets`. By hand: `migrate_run.rs`, `second.rs`, `judge_sites.rs`, `survey_key.rs`,
`transform/report.rs`, `verify_cmd.rs` (`slip_cli`); `slip-fake-worker.rs`, `pool.rs` (`slip_exec`); `slip_kiln`
`parse.rs`; `formats/shard.rs`, `shard.rs` (`slip_model`); `spec/model.md`; `xtask` `census.rs` and
`corpus/generated/tests.rs`.

## How to resolve

- `emitted/*`, `outside.rs`, `symbols.rs`: WP-799 changed nothing there on purpose. Take the new branch's.
- `second.rs`, `Covered::of`: both. Order: `instead: Some` refuses, `moved == 0` refuses, and only THEN
  `rows::held(..)`. With `held` first, a stand-in compiler would release a row that differs. The new branch has
  the first two in that order already.
- Name clash there: the new branch imports `outside::Rows`, the old change imports `migration::Undecided as
  Rows`. Rename the old change's.
- `publication.rs`: keep the old change's. `judge.rs`: `withholds` the new branch's, `refused_by_verify` the old
  change's; without it no reader with a differing row is ever asked.
- `outcome.rs`: `NOT_WHOLE` the new branch's, with `lookup-incomplete`; `undecided` and the strict rule for own
  declarations the old change's. A `lookup-incomplete` beside a row that differs must still refuse: add that
  case.
- `verify_job.rs`: both (`odr_uses |= ladder` and the places are the old change's). No digest may move from the
  two together.
- Store: section 56 `differing_rows` before 57 `symbols`, in encode, decode, names, render and read.
  `SECTION_NAMES` becomes 40 (39 on the new branch).
- Digest scheme: 23 (the old branch says 15; the new base uses 22). Goldens only by the tests' own
  regeneration; only the number may change in them.

## Tests that can turn (tell the package's owner before an expectation changes)

- The second judge now refuses every changed string constant, so a right program with a stringised name can
  turn from published to refused.
- `a_structured_binding_that_moves_is_refused`: its reason text goes.
- All of `differing_rows.rs` where the front end lacks a name; first
  `an_operator_of_the_destination_that_a_printer_finds` and `the_code_decides_wherever_the_row_happened`.
- `closed_world_limits.rs` never ran with WP-799: its wrong programs must stay refused with a GCC database.

## To add at the merge

- A row that differs with (a) another compiler answering, (b) a missing name, (c) `--allow-not-asked`: (a) and
  (b) hold the reader, (c) lists the row as code that no reader compiles.
- Two mutants: "`instead` accepts a row that differs", "`lookup-incomplete` beside a row that differs". Then all
  28 again; their text patterns must be found anew.

## Texts that are wrong after the merge

- Spec limit "a symbol that c++filt does not read" with its counts (26, 87, 65 of 104 units): the comparison no
  longer reads demangled names. It becomes "a symbol the front end does not name"; the counts go.
- Spec section 2, "a function that no command emits": it means no command THE FRONT END TAKES. A command it does
  not take can compile such a function; say so.

## Rulings to keep

- Own undecided declarations are released only if undecided the same way in both images. No right program was
  found that needs more.
- Sites at a class made from a template: released and listed. Variable and namespace scope: held.
- Rows that may have further places are marked, counted by reader, and held by `--hold-unseen-rows`.
- Section 55 is built nowhere; the number stays reserved.

## Figures

None is valid. The library slice in both modes and the 104 units with a full destination must run on the merged
head (not in this package). The PR text has four columns (records alone, equal undecided rows, comparison only,
held), all open. On the slice expect the same stop as the base while names are missing: the comparison cannot
accept a reader it cannot name.

Stated limit to keep in the PR text: for code that no command compiles, verify knows that the found set changed
and the run publishes all the same; the printed list is the record of it.

## Do not redo

The cost of `odr_uses` (+0.39 %), the 14 forms of class sites, the failed-attempt programs, the `wp513` cause
(landed).

## Other branches

`wip/799-store54` `05d12bf251` (section 54, texts of accepted literals) was meant for the second judge, whose new
head pairs no texts; keep it only for a later package that accepts right text changes. The `wip/799-t3*`,
`wip/799-trial*` and `wip/799-sites` branches are trials and tools: never into a PR.

## One program to try

`docs/wp/WP-799.md`, "For the next front end": the right twin of a failed lookup. The new pin is on `main`, so it
can be run after the merge.
