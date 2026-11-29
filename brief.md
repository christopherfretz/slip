# Re-check of WP-186 fix round 2 (API-D4a typed claims checker; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-186 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-186 is the typed claims checker (`slip_digest::claims`, `slip_verify::claims`, DECL v5 section 3 `assumptions`). It proves that an edit preserves behaviour because a condition is decided or an operand is neutral. It folds through Kiln's `Oven::try_fold` and through a structural evaluator (`eval.rs`).

This is trusted base:
- **A false `Proved` is a wrong answer.**
- No plan field may be believed without recomputing it.

Fix round 1 was neon's. Round 2 was done by an Opus implementer here.

## Read
- The FR1 re-check this round answers: `/Volumes/AgentWork/slip-helper/.build/review-186/b/findings.md`, items W6, W7, W8, SF1–SF5 and N-a. Its probes are in `.build/review-186/b/probes/` and its mutants in `b/mut/`.
- The first review, `.build/review-186/findings.md`, for the classes.
- `docs/wp/WP-186.md`, with the "Fix round 2" section and its mutation table.
- `spec/verify.md` §11 (§11.3–§11.5 are amended).

## The unit
- Head `02a2f4b0`, now on neon's branch `wp/186-typed-claims-checker` (PR #35).
- It is off neon's `02d2aab9`, with main merged at the time. The coordinator gates it with current main merged, separately.
- Review the round with `git diff 02d2aab9 02a2f4b0 -- crates spec docs`, minus main's changes. The fix commits are `8edf02a7` and `02a2f4b0`.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186c`, detached at `02a2f4b0`. It is yours alone.

## The implementer's claims
- **W6:** integers over 128 bits are NotEvaluable at every entry point, with `debug_assert`s in `mask_bits` and `sign_extend`.
- **W7:** a positive reach set of non-template contexts, plus a refusal for any dependent ancestor. This applies to claim places, root sites and landed places.
- **W8:**
  - root callees are resolved by qualified lookup;
  - more than one function gives `AmbiguousRootCallee`;
  - two root assumptions for one function with different values make the site not a root;
  - §11.3 is rewritten.
- **SF1:** an enum value out of range is `Finding(InvalidRootValue)`. Conversions to an enum with a restricted range are kept away from Kiln, whose fold wrongly accepts `static_cast<E0>(5) == 5`, and the structural path refuses them.
- **SF2:** every internal-linkage callee is refused.
- **SF3:** the ConstStore is restored after a caught panic.
- **SF4:** the differential's one-sided counts are logged and pinned: `kiln_only` 4, `checker_only` 79.
- **SF5** and **N-a**: done.
- 35 mutants: 33 killed in batch, M2 killed by a new test, and O3 argued equivalent to SF2.

## The questions
1. **W6–W8 closed as classes?** Re-run the FR1 re-check's probes. Then go past them with your own variants.
   - **W6:**
     - widths 129–256 through every operator and conversion;
     - `__int128` at its limits;
     - a wide value reached through a template argument, a constexpr variable, a macro, or a root's return;
     - shifts at and past the width.
   - **W7:**
     - every context where a dependent expression can sit inside a non-template entity: a member of a local class in a template, a lambda in a template's default argument, a variable template, `if constexpr` discarded branches, requires-expressions, a friend defined in a class template, a nested class of a partial specialisation;
     - is the reach set really positive, so that an unlisted context is refused rather than accepted?
   - **W8:**
     - using-declarations bringing in more overloads;
     - inline namespaces;
     - `extern "C"` in two namespaces;
     - a function and a function template;
     - hidden friends;
     - default arguments;
     - ADL-only functions.

     Can any shape match a root to the wrong function, with no `Ambiguous`?
2. **SF1's new route (TB).** Enum conversions now bypass Kiln.
   - Is the structural evaluator's enum value range right? Check:
     - unscoped enums with no fixed type;
     - negative enumerators;
     - `enum : bool`;
     - the bit-width rule ([dcl.enum]/8);
     - scoped enums;
     - an enum behind a typedef or `using`;
     - an enum in a template.
   - A value inside the range must still be Proved; a value outside must never be.
   - Compare each with clang on this host, in a constant expression and at run time.
3. **`checker_only` 79 (TB-critical).** The implementer gives the classes as 39 reference bindings, 34 narrow `_BitInt` nodes and 6 enum conversions.
   - Sample at least 3 per class against clang. Is any value wrong, or does any rest on something Kiln declined for a soundness reason?
   - The 4 `kiln_only` are on `FENV_ROUND`: is the checker's refusal right?
4. **The implementer's Kiln claim.** Kiln makes a duplicate cast with no parent on the left operand of every binary operator, so `kb` in `kb > 0` is NotProved. Confirm it with a dump. Say whether a claim on such an operand can ever be wrongly Proved, or only refused.
5. **Mutants.**
   - Re-run the round's 35 mutants and the FR1 re-check's survivors.
   - Add up to 8 of your own aimed at Q1–Q2:
     - reach set made negative;
     - the enum range taking the underlying type's range;
     - qualified lookup stopping at the first namespace;
     - the contradictory-roots check off;
     - W6 applied only to casts.

     Each must be killed by a non-`zz` test, or it is a finding.
   - Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest`: `--lib`, `--test claims`, `--test fold_differential`;
   - `slip_model`: `--test claims`, `--test declared`, `--test formats`;
   - `slip_verify`: `--test claims`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test claims`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-186c`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-186/c/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- `git status --short` must be empty at the end.

## Final message
Your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes;
- the status of each FR1 re-check item;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a reproduction.
