# Probe: A8 group closure (rule C5) on a two-command LLVM mini

Reduced repro of `unknown.session_refused.no_evidence` (an all-`None`
`SplitSegmentRefusal { reason: NoEvidence }` with no refused openings).

## Shape

- Two commands from LLVM 19.1.7: `llvm/lib/Support/CommandLine.cpp` and
  `llvm/unittests/Support/CommandLineTest.cpp`, corpus flags (`-O3 -DNDEBUG`,
  no RTTI/exceptions), closed world (`--closed-world --placement-assumptions`),
  `--rebuilt` on the generated-header directory, migration `llvm` -> `mason`.
- `files.txt` lists every file the two commands read (123 files, from
  `clang -MM`). The three `build/include/llvm/Config/*.h` files come from a
  default Linux x86_64 cmake configure of 19.1.7. Nothing else is needed.
- `run.sh <work dir> <rounds>` with `SRC` (tree root) and `SLIP` (binary).
  Base: slip fbca7e2395, Kiln 3bfc1ab7c. Six rounds reach `refusal_free`.

Each command alone does not reproduce: the refusal needs the second command.

## Chain

1. Fleet scope (Kiln, by design). The CommandLineTest.cpp split session is
   refused in `build_split_session` / `validate_cut_boundaries`:
   `PlacementReason::ConditionalArmChangesScope` -> `UnsupportedForm`, cuts
   after `namespace llvm {` inside `#if !GTEST_NO_LLVM_SUPPORT`
   (`gtest/internal/custom/gtest-printers.h`) and in
   `llvm/Testing/Support/SupportHelpers.h`. This is the A8 trigger.
2. A8 observed-unit session: Kiln builds it; every observation passes
   `admit_observed` and the hazard check.
3. `admit_group` is false: the database refused every A8 group `half_live`
   (`assumptions.a8.refused_groups`). Rule C5 (`close_groups`,
   `crates/slip_cli/src/migrate_run/placement.rs`, spec/migrate.md 9.2)
   compares Kiln's liveness across cuts in different files. In the other
   command 39 of the group's files are `Read { live: [true] }` and 5 are
   `Unread` (`instances() = Some([])`), so the set has two members. Slip then
   builds the all-`None` NoEvidence refusal. Kiln's records are complete;
   the step that refuses is Slip's.

## Mutant M1 (probe only, not a fix)

`m1-c5-per-file.patch`, enabled by `M1_C5_PER_FILE=1`: C5 compared per file.
On this shape it equals "drop `Unread` cuts" (only two liveness classes
occur). Result: every A8 group closes, NoEvidence is gone, the
CommandLineTest.cpp `admit_image_lookup_failed` sites in round 2 go from 297
to 0, `refusal_free` at round 3 instead of 5; clang accepts the image.

`slip verify` is `not_verified` both with and without M1, and also for
CommandLineTest.cpp alone: 41 `changed` keys in CommandLineTest.cpp. That is
a separate class, not on this chain.

Kiln -1918 (1a9a64d58c merged locally onto 3bfc1ab7c) changes nothing here.

## Verify

Patch a copy of the tree with `final.patch`, then `clang++ -fsyntax-only`
each unit with the same flags; `slip parse --store <vstore> --plan <plan>
--rebuilt` as above (same `--owned` list) and `slip verify --plan <id>
--store <vstore> --declared <work>/declared.decl --root <src> --post <image>
--round 1` (then `--round 2 --strict-patterns`).
