# Re-check of WP-175 fix round 4 (M4-F2: raw facts, the fold, the basis; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 4 of WP-175 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-175 extracts per-TU facts and folds them into the namespace-migration plan (`docs/design/09-namespace-migration.md`). The plan decides which namespace openings move whole, which split into runs, what stays (S1–S7, `kept`), and the residents.

**A plan that moves a stayer, or splits code so it no longer compiles, is a wrong answer.** This is the operator's first real use case: dependencies keep the old root, so the stayers must stay. An over-refusal (a valid migration refused) is a must-fix only if it is common in real code; otherwise a should-fix.

## Background
- Earlier reviews: `/Volumes/AgentWork/slip-helper/.build/review-175/findings.md`, `b/findings.md`, `c/findings.md`, and **re-check 3, which this round answers: `d/findings.md`** (WB1–WB4, MF4, SF1, notes). Its probes and mutants are in `.build/review-175/d/`.
- The rewriter method is in re-check 1: rename the root `legacy`→`acme` in blocks that are not AllStayers, wrap Mixed runs, then compile pre and post with `clang++-19 -std=c++20 -fsyntax-only`. FR4 shipped a render harness that does this inside the tests: `crates/slip_refactor/tests/relocate_render.rs`. Use it, but do not trust it: check at least five of its images by hand with clang.
- Fix round 4 was done by an Opus implementer here. Its handback is "### Fix round 4" in `docs/wp/WP-175.md`. It claims:
  - **MF1 (WB1, WB2):** each inclusion gets its own candidates and namespace views, merged per (offset, namespace path, included-root). A new fold guard refuses `IncludeSplit` when one span of text holds both a direct stayer and a direct mover, and pins the mover.
  - **MF2 (WB3):** views outside `--from` are recorded with no members; a block is kept only if some view of it is under `--from`. Spec §4.4 and 09 §5.3 amended.
  - **MF3 (MF4):** the members fact has an `outside` list, counted as known units; friend function templates map to their class. Spec kind 3, §4.3, and 09 §5.1 row M7.
  - **WB4:** a friend-first entity is tied to its class both ways (an S7 link); 09 U4 amended. The downward S7 step skips keys that already stay.
  - **SF1:** D7 and D8 as render tests.
  - `is_tu_source_path` knows `.cppm`, `.ixx`, `.cp`.
  - Mutants F1–F9 killed; D4 survives as equivalent; F3 killed only by a reason assertion.
  - The implementer's own caveats: the tie applies to every friend that is the entity's first declaration; 09 U4's `friend_first_declaration` refusal is now unreachable; the kind-3 fact format changed with no version bump.

## The unit
- Head `ed5896ad`, on neon's branch `wp/175-facts-fold-basis` (PR #32). It holds main `afe395aa`. The coordinator gates it with current main merged, separately. Do not run the full ci.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c`, detached at `ed5896ad`. It is yours alone.
- The round: `git diff 7f759324 ed5896ad -- crates spec docs`, minus main's changes (the round's own commits are `2a8de2fe`, `d744a8c0`, `ed5896ad`).

## The questions
1. **WB1–WB4 and MF4 closed as classes?** Re-run re-check 3's probes. Then go past them. The bug classes:
   - an entity the fold does not see as a member of the block it lives in;
   - one text that two views, inclusions or observers read differently;
   - a stayer whose dependents or primaries move without it.

   At least:
   - a header included three times in one TU, at file scope, inside `namespace legacy`, and inside `namespace other`, in each order;
   - one inclusion empty under a macro and one not, with the stayer in the non-empty one, in both orders;
   - `#pragma once` and include guards combined with a second inclusion under a different enclosing namespace (does the guard make the second inclusion empty, and does the fold know?);
   - a header reached through two different include paths (a symlink or `-I` alias) so the FileId differs or not;
   - a view outside `--from` reached only through a macro that expands to the `#include`;
   - the new one-text guard: can it fire on a valid input where the stayer and the mover are in the same span but the migration is fine? Can a stayer and a mover in one span escape it (for example through a nested namespace, a macro body, or an inline namespace)?
2. **The WB4 tie.** It now ties every friend-first entity to its class.
   - Can the tie pin a class that must move, so that the plan is valid but much larger than needed? Can it make the fixpoint pin everything through a chain of friends?
   - Is the result order-independent across observers and openings?
   - Is `friend_first_declaration` in 09 U4 really unreachable? If it is, should it stay as a fail-closed backstop, and is it tested?
3. **The `outside` list (MF3).** Can an entity land in `outside` while it is really inside an opening the fold covers, so that it is counted as known without being folded? Try local classes, lambdas' closure types, entities in a function body inside a moving block, and members of an unnamed namespace inside `legacy`.
4. **The fact format change.** The kind-3 members fact changed without a version bump. Can a fact written by the FR3 code be read by the FR4 code? If yes and it misreads, that is a must-fix (refuse old facts). Check whether any store keeps these facts across runs.
5. **Mutants.**
   - Re-run re-check 3's survivors, and at least 4 of F1–F9.
   - Confirm D4 is equivalent, or show the input that kills it.
   - Add up to 8 of your own aimed at Q1–Q3. Each must be killed by a non-`zz` test, or it is a finding.
   - Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `cargo test -p slip_reduce --test fold`;
   - `-p slip_refactor --test relocate_fold` and `--test relocate_render`;
   - `-p slip_model --test migrate`;
   - `-p slip_cli --test pitfalls`;
   - `-p slip_digest --lib`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_refactor --test relocate_render`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-175e`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-175/e/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and the clang result on both images;
- must-fix, should-fix and notes;
- the status of each of re-check 3's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a reproduction.
