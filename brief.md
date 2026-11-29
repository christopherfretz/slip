# Re-check of WP-186 fix round 1 (API-D4a typed claims checker; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 1 of WP-186 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-186 is the typed claims checker (`slip_digest::claims`, `slip_verify::claims`, DECL v5 section 3 `assumptions`): it proves that an edit preserves behaviour because a condition is decided or an operand is neutral, by folding through Kiln's `Oven::try_fold` and a structural evaluator. It is trusted base: **a false `Proved` is a wrong answer**, and no plan field may be believed without recomputing it.

Read the first review: `/Volumes/AgentWork/slip-helper/.build/review-186/findings.md` (verdict, W1–W5, M1, M2, S1–S5, N1–N7, mutation table). Its probes are in `.build/review-186/probes/` (`zz_probe.rs` p01–p20, `zz_diff.rs`, `cpp/` clang ground truth); mutation scripts in `.build/review-186/mut/`. Also on branch `origin/review-probes/wp186`.

## The unit
- PR #35, head `02d2aab9` (holds main `96ffa2ad`). Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186`, detached at `02d2aab9`, yours alone. The coordinator gates the full ci separately.
- The fix: `git show 597baf53 --stat`; `git diff 21668e85 02d2aab9 -- crates spec docs` minus main's changes. `21668e85` is the reviewed head.
- Neon's claims:
  - **W1:** templates fail closed (`NotProved`) for claim places and root sites.
  - **W2+S2:** `RootSiteReport` carries the matched `CallExpr`'s `expr_id`; the override is typed from the callee's return type via `assumed_to_eval_checked`, surrounding conversions evaluated; out-of-range or wrong-kind values are `Finding(InvalidRootValue)`.
  - **W3+S4:** `Finding(AmbiguousRootCallee)` when more than one canonical `FunctionDecl` shares the spelled qualified name; virtual dispatch and anonymous-namespace calls never match.
  - **W4/N6:** FP is `NotEvaluable` under `FENV_ACCESS ON` (file, block, `#include`, `_Pragma`, constexpr callee), `-frounding-math`, strict/trapping FP exceptions, directed/dynamic rounding, `FLT_EVAL_METHOD != 0`.
  - **W5:** GNU `StmtExpr` fails closed in kept and dropped parts, in the effect and the jump scans.
  - **M1:** every `Oven::try_fold` is wrapped in `catch_unwind`; a caught panic resets the `Oven`, records an internal-error diagnostic and returns `NotProved(InternalError)`; `&Ast` preconditions tightened; K1/K2 tests.
  - **M2:** `fold_differential` fails on panics, uses `common::side_files`, and adds a structural-only column. That column found an **unscoped-enum signedness bug in `eval.rs` (48 disagreements), now fixed**. Corpus: 8,116 sides, full vs Kiln 33,694 agree / 0 disagree, **8 kiln_only (W4) and 77 checker_only**; structural vs Kiln 31,117 agree / 0 disagree.
  - S1, S3 (+ mixed signedness), S5 (E1, E3–E5), N2, N4, N5, N7 fixed; 34 variant tests; 17/17 mutants killed.

## The questions
1. **Every W closed?** Re-run p01–p20 and the clang ground truth. Then attack each W's class with your own variants beyond neon's 34 (listed in `docs/wp/WP-186.md`). In particular:
   - W1: a claim place in a non-template function that calls a template; a class template's non-template member; a lambda in a template; a variable template; `if constexpr` removed branch; an alias template.
   - W2: a root returning an enum, a reference, a `bool` used in arithmetic, a class with conversion operator (must refuse), a root call as an argument to another call.
   - W3: a using-declaration bringing a second overload; a function and a same-named function template; `extern "C"` redeclarations in two namespaces; a friend defined in-class; a default-argument difference.
   - W4: a pragma after the claim's place in the same scope; `#pragma float_control`; a FP op in a callee in another TU-local file.
   - W5: `StmtExpr` inside a lambda body inside the claim; inside a default argument; inside a template argument.
2. **The 77 `checker_only` cases (TB-critical).** The first review had `checker_only = 0`. The checker now gives a value where Kiln declines 77 times. For each class among them: is the checker's value right (clang ground truth on a sample of at least 10, across all classes), and why does Kiln decline? A `checker_only` value that is wrong, or that rests on something Kiln declined for a soundness reason (manifest mode, side effects, FP environment, UB), is a wrong answer. Also examine the 8 `kiln_only`.
3. **The `eval.rs` signedness fix.** Read it. Is the unscoped-enum underlying type now right for every case: no fixed type, values needing more than `int`, negative enumerators, bit-field of enum type, `enum : bool`, and in a comparison and arithmetic with signed and unsigned operands? Was any other part of `eval.rs` changed, and is it right?
4. **M1.** Is every `try_fold` call covered (grep)? After a caught panic, is the `Oven` truly reset (no state leaks into the next claim)? Is unwind safety sound (`AssertUnwindSafe` over what)? Is the build profile `panic = "unwind"` everywhere this runs (check `Cargo.toml` profiles: a `panic = "abort"` profile makes `catch_unwind` useless)? Do the K1/K2 tests really reach Kiln's panic sites (`kiln_oven/src/compile.rs:6601`, `:4608`)? If you get a minimal reproduction of either Kiln panic, give it as standalone C++ for the Kiln agent.
5. **M2.** Does the differential test now fail on a panic and on any disagreement? Is the structural column really independent of Kiln's fold (no shared path)? Are missing includes counted separately?
6. **Mutants.** Re-run the first review's survivors (M2, R1, R2, R3, K1, E1) and at least 4 of neon's 17. Add up to 8 of your own aimed at questions 1–3.
7. **Regressions.** `slip_digest --test claims`, `--test fold_differential`, `--lib`; `slip_model --test claims`, `--test declared`, `--test formats`; `slip_verify --test claims`.

## Method
- Narrow tests only: `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p <crate> --test <target>`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them under `/Volumes/AgentWork/slip-helper/.build/review-186/b/` and delete the originals by explicit path.
- Apply mutants one at a time; revert each with `git checkout -- <file>`.
- `git status --short` must be empty at the end, apart from `kiln`.
- Any work directory: a private `SLIP_TEST_ROOT` under `/build/slip-helper/` (remove it after).

## Host rules
- Source env.sh in the same command as cargo. No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.

## Final message
A verdict line: merge as trusted base, or not. Then findings ranked: wrong-answer (a false `Proved`); must-fix; should-fix; note. Each with file:line, a probe, clang ground truth where it applies, and a fix. Include each first-review item's status (closed/open), the mutation table, and any Kiln findings with standalone reproductions. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-186/b/findings.md`; if writing is refused, put the whole text in your final message.
