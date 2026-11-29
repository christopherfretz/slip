# Re-check of WP-175 fix round 3 (M4-F2: raw facts, the fold, the basis; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 3 of WP-175 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-175 extracts per-TU facts and folds them into the namespace-migration plan (`docs/design/09-namespace-migration.md`). The plan decides:
- which namespace openings move whole;
- which split into runs;
- what stays (S1–S7, `kept`);
- the residents.

**A plan that moves a stayer, or splits code so it no longer compiles, is a wrong answer.** This is the operator's first real use case. Dependencies keep the old root, so the stayers must stay.

## Background
- Earlier reviews of this unit:
  - first review: `/Volumes/AgentWork/slip-helper/.build/review-175/findings.md`;
  - re-check 1: `review-175/b/findings.md`;
  - **re-check 2, which this round answers**: `review-175/c/findings.md`. It found WA1–WA5, MF-A–MF-D and SF-A.
- Its probes are `review-175/c/zz_probe_175c.rs` and `zz_probe_175b.rs`. The rewriter method is in re-check 1: rename the root `legacy`→`acme` in non-AllStayers blocks, wrap Mixed runs, then compile pre and post with `clang++-19 -std=c++20 -fsyntax-only`. Use that method.
- Neon's FR3 handback, commit `84ceaaa7`, claims:
  - **WA1:** Pass 3b walks `ast.decl_extents` through a per-file containment index and catches every explicit instantiation form.
  - **WA2:** `BlockAcc` keeps each view's `(namespace_path, in_included_root)`. Disagreeing views that are not `AllStayers` refuse `IncludeSplit`, with `subtree_movers` pinned across all views.
  - **WA3:** `canonical_unit_entity` maps Class/Function/Var template instantiations. `fold` fails closed with `FoldError::UnitUnknown` on any owned stay-set key that no `MembersFact` holds, and this also fixed a pre-image key bug in `ownership.rs`.
  - **WA4:** S7 propagates both ways (iff). V4f is reversed.
  - **WA5:** declared-only hidden friends become `DeclaredOnlyMember` of the lexical class's unit.
  - **MF-A:** nested `macro_body` refusals attach to the root opening, with pins.
  - **MF-B:** a `slip.migrate.local_unit.v1` key `(key, declaring_file)` for internal-linkage and unnamed-namespace units.
  - **MF-C:** the `unknown entry` error prints the trimmed line text.
  - **MF-D:** a linear-growth test, 1,600 vs 6,400 openings, ≤ 5.2×. Measured 4.58× in release.
  - **SF-A:** `ObserverErrors` names the observer's main file.
  - 4 variant suites, 6 unit tests and 12/12 mutants killed.
  - Neon ran its listed targets unfiltered.

## The unit
- Head `7f759324`, which holds current main `43cec8fc`.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c`, detached at `7f759324`. It is yours alone.
- The coordinator gates the full ci separately. Do not run one.
- The round: `git show 84ceaaa7`, plus `git diff a2e5821f 7f759324 -- crates spec docs` minus main's changes.

## The questions
1. **Are WA1–WA5 closed, as classes?** Re-run re-check 2's probes. Then go past neon's suites. The bug classes are:
   - an entity that the fold does not see as a member of the block it lives in;
   - one entity that two views or observers disagree about;
   - a stayer whose dependents or primaries move without it.

   For each probe, build the post-image with the rewriter and compile it. Try at least these:
   - an explicit instantiation declaration (`extern template`) at member level, and one at namespace scope of a nested namespace;
   - an explicit instantiation of a member of a nested class of a class template;
   - a partial specialisation pinned by S2 while its primary moves, and the reverse;
   - an explicit specialisation of a member function of a class template, pinned;
   - a variable template's partial specialisation;
   - a hidden friend that is defined in one TU and only declared in another;
   - a friend function template;
   - WA2's shape with three observers: member level, file scope, and inside a nested namespace;
   - an owned header included twice in one TU under different macros;
   - a TU-local entity (`static`, unnamed namespace) with the same name in two TUs, one a stayer and one a mover. Check that MF-B's key keeps them apart, and that it never merges two internal-linkage entities in one header included by two TUs. For an entity in a header, is the declaring file the header? Is that right?
2. **`FoldError::UnitUnknown`.** Is it reachable on valid input? It should fail closed, but a valid codebase must not hit it.
   - Try the shapes WA3 fixed, under `#include` and macros.
   - Find what neon's "pre-image key bug in `ownership.rs`" was, and whether its class (a key computed in post-image terms where the pre-image is needed) appears anywhere else.
3. **WA4's iff propagation.** Can it make the fixpoint pin everything, through a cycle or through a primary with many dependents? Is the result order-independent across observers and openings?
4. **MF-D cost.** Re-run re-check 2's scaling probe in debug at 10, 1,600 and 6,400 openings. Then check that the new test fails on a quadratic mutant: reintroduce the per-opening recompute.
5. **Mutants.**
   - Re-run re-check 2's survivors and at least 4 of neon's 12.
   - Add up to 8 of your own, aimed at Q1–Q3.
   - Revert each with `git checkout -- <file>`.
6. **Regressions.** Run each of these:
   - `cargo test -p slip_reduce --test fold`;
   - `-p slip_refactor --test relocate_fold`;
   - `-p slip_model --test migrate`;
   - `-p slip_cli --test pitfalls`;
   - `-p slip_digest --lib`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_refactor --test relocate_fold`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-175d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background. Wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-175/d/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern.
- No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and the clang result on both images;
- must-fix, should-fix and notes;
- answers to Q1–Q6;
- the status of each of re-check 2's items;
- the mutation table;
- Kiln findings, each with a reproduction.
