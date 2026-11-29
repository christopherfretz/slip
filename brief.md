# Review of WP-191: the Kiln pin moves to `fd3b10ed0` (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-191 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-191 moves Slip's Kiln submodule from `040bc36bf` to `fd3b10ed0` (Kiln PRs #948–#962) and adapts Slip to it. That includes:
- `RefRole::Label`;
- `REF_BUILTIN` and KM1's operator rows with `how=` and ADL sets, which become the source for WP-176's `operator_exprs` and `associated_set`, with the walk kept as a cross-check;
- `std_config` returning `Result`;
- the narrower `decl_qualifier` and the new `explicit_inst_qualifiers`;
- the schema rows;
- the format numbers (PCH 193, image 106).

This is trusted base. A pin move can change verdicts silently. **A verdict that becomes `equal` or `verified` because a reader lost a fact, read a default, or read a row it does not understand is a wrong answer.** When unsure, fail closed with a named cause.

## Read
1. `docs/wp/WP-191.md` on the branch: the whole of Scope, "What is decided", Tests, Rules, and neon's Handback. The Rules section lists the questions this review must answer, and they are repeated below.
2. `spec/landed/digest-kinds/WP-023.md`, "When the Kiln pin moves".
3. WP-176's decision 5, in `docs/wp/WP-176.md`, and 09 R6b and §20 in `docs/design/09-namespace-migration.md`.
4. For each Kiln change, Kiln's own spec in `kiln/spec/` at the pin; for example §21.2 "Instantiated expressions" in `kiln/spec/ast.md`. Kiln's `git log 040bc36bf..fd3b10ed0 --first-parent` inside `kiln/` gives the PRs.

## The unit
- PR #39, branch `wp/191-kiln-pin-fd3b10ed0`, head `5127ad81`. It holds main `43cec8fc`, and its gate passed (`.build/wp191b-ci.log`).
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191`, detached at `5127ad81`. It is yours alone.
- **First:** check that `git -C kiln rev-parse HEAD` is `fd3b10ed02b2ca08f169dac5774c6fb7033a9e22`. If it is not, run `git submodule update kiln` (no `--remote`) and check again.
- The change: `git diff 43cec8fc 5127ad81 -- . ':!kiln'`, plus the submodule move.

## The questions
1. **A schema row blessed without a reason.** Read the diff of `crates/slip_digest/src/tables.rs` (and any blessed table) line by line. Every new or changed row must be either read, or `unsupported` naming the package that will read it. List any row that is neither.
2. **An option that came on.** Find every `FrontEndOptions` field and `-fkiln-*` flag Slip sets, before and after. Is `decl_extents` at Slip's previous value, as decision 3 requires? Is any option on that was off, other than the facts the table names?
3. **A verdict that changed without its ruling.**
   - Compare the blessed expectations (equal/differ/indeterminate fixtures, rename suites, `xtask transform`, operator tests) between `43cec8fc` and `5127ad81`. Each changed expectation needs a row of the Scope table that explains it.
   - Neon reports zero `xfail`s added, and some removed. For each removed `xfail`, check that the test passes for the reason the Kiln change gives, not by accident.
4. **A fact a reader lost with `decl_qualifier`'s narrower answer (#961).**
   - `git grep decl_qualifier explicit_inst_qualifiers` on the head. For each caller, say what it read at the old pin and what it reads now.
   - Build pairs where the lost fact matters, and check each with clang (`clang++-19 -std=c++20 -fsyntax-only`) and with Slip. Cover:
     - a member explicitly instantiated twice, qualified and unqualified, in both orders;
     - an explicit instantiation of a class template member through a typedef qualifier;
     - an explicit specialisation of a function template and of a variable template, qualified;
     - a friend's qualifier (WP-126's friend forms).
   - A requalification that changes meaning while Slip says equal is a wrong answer.
5. **An unmapped entry that does not fail closed.**
   - `REF_BUILTIN` (64) and `how=builtin`: does every reader place it, or fail closed? Try a built-in candidate on a class operand, on an enum operand, and on an operand from a macro.
   - `RefRole::Label` (17): is it mapped as a local entity? Does WP-149's `UnsupportedRole` still fail closed for every role Slip does not map? Mutate the mapping to drop Label and check that a test fails.
   - `std_config` `Err`: is it an input error naming the configuration, never a panic?
   - KM1's cross-check: when the walk and Kiln's row disagree, is the result `Unknown` in release, not only under `debug_assert`? Force a disagreement (a mutant or a synthetic row) and show the result.
   - §21.2 folds: does any reader that needs a fold's inner combination fail closed, as the table says?
   - Kiln WP-3724 (a dependent `T(a, b)` with no `(`): is there a test that a reader of that extent fails closed?
6. **Format numbers.** Are PCH 193 and image 106 stated consistently everywhere the WP lists? Is a store or image made at the old pin refused or rebuilt, never read? Name the test that shows it, and run it.
7. **KM1 operator answers.** Run WP-176's operator tests. Check that `udir=` (#962) is reported as known for the rows the table names, and that 09 §20's `operator-udir-unknown-refused` has its post-pin expectation in the handback. Build at least 4 operator pairs beyond the tests, through ADL on a class in another namespace, a hidden friend operator, a member and non-member candidate, and a built-in candidate on an enum. Compare them with clang.
8. **Mutants.** Add up to 8, aimed at Q4–Q7:
   - `explicit_inst_qualifiers` read only first or last;
   - the KM1 disagreement turned into "trust Kiln";
   - `REF_BUILTIN` mapped to a default entity;
   - Label dropped;
   - the format number check removed;
   - and others you choose.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
9. **Regressions.** Run each of these:
   - `slip_kiln`: `--lib` and its tests;
   - `slip_digest`: `--lib`, `--test equal`, `--test differ`, `--test tables`;
   - the rename suites in `slip_cli`;
   - `cargo xtask transform`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_kiln`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-191`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-191/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs (the coordinator runs the lib/Support comparison after the merge).
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a pair and clang's result;
- must-fix, should-fix and notes, each with file:line;
- answers to Q1–Q9;
- the mutation table;
- Kiln findings, each with a standalone reproduction (the Kiln agent cannot read Slip's repository).
