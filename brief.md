# Re-check of WP-191 fix round 1: the Kiln pin moves to `fd3b10ed0` (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking neon's fix round 1 of WP-191 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-191 moves Slip's Kiln submodule from `040bc36bf` to `fd3b10ed0` and adapts Slip to it. Its centre is KM1's operator rows, which become the source for WP-176's `operator_exprs` and `associated_set`, with Slip's own walk kept as a cross-check:
- Phase 1: written rows (`WrittenRef`);
- Phase 2: instantiated rows (`SpecRef`, Kiln `ast.md` §21.2).

This is trusted base. **A verdict that becomes `equal` or `verified` because a reader lost a fact, read a default, or read a row it does not understand is a wrong answer.** A walk-only fact given as `Known` where Kiln has no row is a wrong answer too. A debug panic on valid C++ is must-fix. When unsure, the code must fail closed with a named cause.

## Read
1. **The review this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-191/findings.md`:
   - MF1: a debug panic in Phase 2;
   - MF2: built-in fold combinations given as known facts with the wrong extent;
   - MF3: generic-lambda instantiations missing;
   - SF1 to SF5;
   - the notes.

   Its probes and mutant logs are in `.build/review-191/`.
2. `docs/wp/WP-191.md` on the branch, with neon's FR1 handback.
3. `kiln/spec/ast.md` §21.2 and §18.13.1 at the pin.
4. `spec/digest.md` and `spec/landed/digest-kinds/WP-191.md`, as amended.

## The unit
- PR #39, branch `wp/191-kiln-pin-fd3b10ed0`, head `2badc0e8`. It holds main `96c95f0b`, which is current. Neon reports a green full `cargo xtask ci` on that head. That is the gate; do not run it.
- The round's own commit is `c44fc33d`, plus `2badc0e8` (clippy). `a4280ac8` and `30134128` merge main.
- Review the round with `git diff 5127ad81 2badc0e8 -- . ':!kiln'`, minus main's changes.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191b`, detached at `2badc0e8`, Kiln at `fd3b10ed0`. It is yours alone. Check first that `git -C kiln rev-parse HEAD` is `fd3b10ed02b2ca08f169dac5774c6fb7033a9e22`.

## Neon's claims
- **MF1:**
  - All six `check_kiln_rows` `debug_assert!`s are now Phase 1 only. Phase 2 gives `Unknown(..)` with `KilnWalkDisagreement`.
  - NSDMI `current_spec` switching is fixed for class templates and nested class templates.
  - A bounded `(` fallback (`RowFallbackBounds::SpecCall`) handles Phase 2 calls whose `loc` is `begin_loc(callee)`. It fails closed on 0 or more than 1 match.
- **MF2:**
  - In Phase 2, a missing `SPEC_BUILTIN` row never makes `Builtin` or a `Known` set.
  - In Phase 1, walk-only `Builtin` is kept only for §18.13.1's no-row forms: `=` on a non-class, `[]` with no class operand, and `&C::m`.
- **MF3:** `push_lambda_children` follows `described_template(op)` and queues its specialisations for Phase 2. It also walks `info.constraint` for concepts.
- **SF4:** `emit_unmatched_spec_rows()` makes any `SpecRef` operator row that Phase 2 did not match fail closed (`operator/unwalked-spec-row`). `check_walk_agrees_with_kiln` cross-checks `SpecRef` rows in both directions.
- **SF5:** the dead `check_std_config` is removed.
- 12 variant probes and 8 mutants, all killed.

## The questions
1. **Are MF1 to MF3 closed as classes?**
   - Re-run the first review's probes, including the 12 shapes of `zz_191.rs` and the folds.
   - Then go past them:
     - any Phase 2 path left that can panic. Grep for `debug_assert!`, `assert!`, `unwrap()`, `expect(` and index operations in `written_ops.rs` and `written_operators.rs`, and say why each cannot fire on valid C++. Build what you can, with a debug build: deeply nested generic lambdas, a generic lambda in a default argument, a lambda in an NSDMI of a nested class template, a constrained generic lambda, `operator()` called through a surrogate, and a recursive generic lambda through `auto self`;
     - any `Known` or `Builtin` fact without a Kiln row. List every constructor of `OperatorCallee::Builtin` and of a `Known` set on the head, and for each say which Kiln row it rests on, or which §18.13.1 no-row form;
     - check each of the three Phase 1 no-row forms against §18.13.1's text. Is `=` on a non-class also safe for an enum with a user `operator=` (it cannot have one), for a reference, and for a class-typed member of a union?
     - the `(` fallback: two calls that start at the same callee location (`f(a)(b)`, `x.f(a)(b)`, `(f)(a)`, a macro that expands to two calls). Can the bounded match pick the wrong row and still be "unique"?
2. **SF4: an unmatched row fails closed.**
   - Is every non-allocation `SpecRef` operator row either matched or reported? What does "non-allocation" exclude, and is the exclusion right (`new`/`delete` with placement and class-specific forms)?
   - Can a matched row match the wrong walk entry: same location, different spec?
3. **What reaches a verdict.**
   - The new `Unknown` causes (`operator/no-kiln-row`, `operator/unwalked-spec-row`, `operator/unplaceable-kiln-row`, `KilnWalkDisagreement`). Do they make the TU or the unit indeterminate, or can a consumer (`associated_set`, G-pat, the reach gate) ignore an `Unknown` and treat the set as empty?
   - Trace one each end to end, through `slip verify` and `slip parse`.
4. **Regressions against the old pin.** How many operator facts that were `Known` at `5127ad81` are now `Unknown` on the fixtures and on a few `lib/Support` TUs? Use a debug build, with no corpus run. A large drop is an over-refusal to report, with the shape. WP-189's G-pat and WP-122's reach audit read these facts.
5. **SF1, SF2, SF3 and the notes.** Is each done as the first review asked? SF5: confirm that nothing else called `check_std_config`, and that `run_front_end`'s `Err` is reported with a cause.
6. **Mutants.**
   - Re-run the first review's mutants, and neon's eight.
   - Add up to 6 of your own aimed at Q1 to Q3. For example:
     - the `(` fallback accepting the first of two matches;
     - a Phase 1 no-row form widened to any `=`;
     - `emit_unmatched_spec_rows` skipping rows of one kind;
     - `described_template` queuing the pattern but not its specialisations.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.** Run:
   - `slip_kiln --lib`;
   - the `written_operators` target;
   - `slip_digest --lib` and `--test rules`;
   - `slip_digest --test spelling`, if it exists.

   Find the target names in the handback.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_kiln --lib`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-191b`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-191/b/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with minimal C++, clang's result and Slip's;
- must-fix, should-fix and notes, each with file:line;
- the status of each of the first review's items;
- answers to Q1–Q7;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
