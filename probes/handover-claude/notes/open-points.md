# Open points by package

Only what is likely to be missing from the package files, the specs and the PR texts. Shas are on origin. State of 2026-12-25; nothing was built since.

**WP-713 (#496).** Not cured: a member function's key leads to no mover. An `extern` variable declared again in the body of a template has no
symbol row (`slip_digest/src/symbols.rs`, `has_symbol`). Only a command that reads a changed file, or does not say, needs its compiler. The
definition that ends a run is not named (`pass_abandoned`). A pinned friend can split a class from its operators: `pin-spread.md`.
`scripts/713-files/r1/holes.py` holds programs about changed texts.

**WP-804 (#504).** `wip/804-state` c01394e974 has the rework except one item: in `emitted/asm.rs` of #496, `MADE` is U+0003, the same character as
`SLOT_OPEN` in `slots.rs`, and git merges that without a conflict. Give the slots two other characters and extend `MARKS`; the test
`wp713_a_mark_that_a_compiler_wrote_is_found` expects four characters. `scripts/804-files/forged-label/` has programs that forge such a label.
Not run on that head: hosted, the other `migrate_run` tests, the library slice.

**WP-784.** `wip/784-state` be7433db97: the last assert, `not_refused_whole`, was never compiled or run, nor was its mutant
(`scripts/784-files/whole-file-mutant.patch`, `whole.sh`: `none` has to pass, `U` and `E` have to fail). The digest tests were not run after the merge of #488.

**WP-785.** `wip/785-state` 4587b5d92e: three `wp584` tests are red. They come first.

**WP-788.** `wip/788-state` 41208a9ffc waits for a newer front end. `wip/788-empty-argument-head` is a trial and no candidate.

**WP-791.** Its package file still lists a block-scope `extern int zz();` as a limit. #497 has cured it (`right_member_17/20/23`): strike the line.

**WP-793.** Needs a front-end record first: a using-declaration moved onto the namespace of the entity that it names. WP-801 has landed since the
chain was traced, so trace again what is left. `scripts/793-files/trial-switches.diff` switches the refusals off one at a time.

**WP-796.** The refusals at `StreamSwitch` and `PrintValue` were not reproduced on a small program; the next try is the candidates inside the real
`DiagnosticTest.cpp`. The collision rows come from `using llvm::isa;` in `clang/Basic/LLVM.h:55` and belong to WP-793. Limit to write down with a
test: the collision query answers `Ok` for `using enum D;` where `D` is an alias, although the edited text names another enumeration. The edited parse decides.

**WP-805.** `scripts/805-files/brief.md` has the counts and the proposal: an owned entity counts for the run-wide rule only if an owned file
defines it. `wip/directive-mutant` 8d1783bf09 is a counting tool and never for main; its front-end commit c18298ad54, a merge of
28305c7cb3 and c38aac630a, is on no remote.

**WP-807.** A marked lookup set ends the run today (`relocate/holds.rs`, `finish(per_file, "lookup_unknown")`). Way in: the unit keeps its facts with a
word "not readable", and the fold enters it into the existing `frozen` map. Trap: in an ordinary function body a marked set leaves no digest row, so
only the stop guards it. Do not narrow the stop before the freeze carries that case alone. Programs: `scripts/802-files/reqlambda/`.

**WP-710 (#465).** The rule for turned directives left the package; `wip/710-openers-rule` e6e8ffead3 has it whole. Its hole: a computed include
reaches the same file by another search directory or spelling, and `#include_next` goes on from another place. Compare the spelled path
and the search position too, not only the file.

**WP-702 (#499).** Propose the callee written qualified first, and the stay only when that is refused.

**WP-787 (#498).** Hold what the old program resolved at the refuted place, by the record's key.

**WP-782 (#503), WP-730 (#476).** Local runs green, hosted run cancelled. Order: #465, #476, #503, by merges only.
