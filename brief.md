# Re-check of WP-175 fix round 5 (M4-F2: raw facts, the fold, the basis; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 5 of WP-175 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-175 extracts per-TU facts and folds them into the namespace-migration plan (`docs/design/09-namespace-migration.md`). The plan decides:
- which namespace openings move whole;
- which split into runs;
- what stays (S1–S7, `kept`), and the residents.

**A plan that moves a stayer, or splits code so it no longer compiles in any reading, is a wrong answer.** This is the operator's first real use case: dependencies keep the old root, so the stayers must stay. An over-refusal is a must-fix only if it is common in real code; otherwise it is a should-fix. A refusal that never converges is a must-fix.

## Read
1. **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-175/e/findings.md` (WC1 = MF-E1, SF-E1, SF-E2, SF-E3). Its probes (`zz_probe_175e.rs`), its hand images (`images/nested_policy/`) and its mutants (`mut/`) are in `.build/review-175/e/`. Re-check e explains the rewriter method; earlier re-checks are in `.build/review-175/{,b,c,d}/findings.md`.
2. The FR5 brief with the rulings: `/Volumes/AgentWork/slip-helper/.build/impl-175-fr5/brief.md`.
3. `docs/wp/WP-175.md` "### Fix round 5 (Opus implementer, 2026-11-29)" and `spec/landed/edits/WP-175.md`; `09` §5.3 and `spec/migrate.md` §4.4 as amended.
4. The render harness `crates/slip_refactor/tests/relocate_render.rs`. Use it, but don't trust it: check at least five of its images by hand with clang.

## The implementer's claims
- **MF-E1:** `nesting_split_roots` in `fold.rs` detects both of the following:
  - a member span that is a direct member of two blocks of one file;
  - a direct stayer inside an opening it does not belong to in that reading.

  The root then refuses `include_split` with its subtree's movers, and `block_refused` is set along the chain. A root left with no movers becomes `AllStayers`. The both-pinned probe converges in 2 rounds.
- **Its narrowing, which the coordinator accepted provisionally (test it hard):** a span that every reading reads as a mover does not trigger the refusal. The reason given: otherwise every header whose `ABSL_NAMESPACE_BEGIN`-style inline namespace varies by configuration would stay whole. The variants with the stayer before or after the conditional opening split in one round and compile.
- **SF-E1, broader than the ruling, also provisional:** no block-level refusal ever keeps an empty pin set.
  - If the root has movers, the refusal moves to the root with those movers.
  - Otherwise the root and everything in it are kept whole.

  This also covers N2 (included root) and MF-A (macro brace). A nested block is never kept whole on its own inside a mixed root.
- **SF-E2:** `render_sfe2_friend_in_outside_specialisation`; G5 is killed.
- **SF-E3:** `check_ties` after the fixpoint fails closed with `fold: friend_first_declaration: …` if any link has one end staying and the other moving. It checks every S7 link, since the fold cannot tell friend ties apart. A unit test covers it with a synthetic violation.
- **Variants:** 72 render cases, with all images compiling. Four plans were checked by hand (`.build/impl-175-fr5/hand/`).
- **Mutants:** E1–E4, F1–F9 and G1–G7 are killed, except G2 (conservative) and G3 (equivalent). E2 survives `relocate_render`, which renders only the converged round.
- **On re-check e's probe:** it passes 20 of 21. The claim is that the failures are in the probe's inputs: `legacy::v2::Y` is not a real mark name for an inline member, and `zze_inline_macro_ns` has an ambiguous pre image.

## The unit
- Head `3a66b6ec` on neon's branch `wp/175-facts-fold-basis`, holding main `e12bc51f`. The coordinator gates it with main merged.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c`, detached at `3a66b6ec`. It is yours alone.
- The round: `git diff ed5896ad 3a66b6ec -- crates spec docs`, minus the main merge `ce1610f4`.

## The questions
1. **MF-E1 closed as a class (one text read two ways, through nesting)?** Re-run re-check e's probes; fix the two inputs the implementer names only if they really are wrong, and say so. Then go further:
   - three readings, where the nested opening is present in two of them with different names;
   - a nested opening present in one reading only, holding no stayer but adjacent to one;
   - the both-pinned shape across 3 TUs;
   - an `ABSL_NAMESPACE_BEGIN` shape where the inline namespace's name differs per configuration and a stayer exists in only one configuration;
   - a conditional opening whose closing brace is in a different conditional from its opening;
   - nesting that differs through `#include` of a header that opens a namespace.
2. **The narrowing (all-mover spans).** It is safe only if the wrap or split it writes compiles in **every** reading and moves no stayer. Attack it:
   - all-mover spans whose split point lies inside the conditional opening in one reading;
   - a stayer outside the span but inside the same block in one reading only;
   - a policy stayer and an S2 stayer;
   - a reading in which the span is empty;
   - nested inline namespaces two levels deep.

   Compile every reading's pre and post. Is the narrowing stated in 09 §5.3 and `spec/migrate.md` §4.4? Should it stand? Give a recommendation.
3. **SF-E1 as broadened.**
   - Can "the root and everything in it kept whole" keep a mover that a non-`--from` view needed moved? Can it hide a disagreement that does break the text?
   - Does moving the refusal to the root ever pin a mover that should not be pinned, and cascade until the whole header stays? Count it on the render cases.
   - Does every round converge? Give the largest round count you can build.
4. **SF-E3.** Is `check_ties` reachable on any real input, or only on a synthetic one? Does it reject a valid plan in which an S7 link legitimately has one end staying, for example a forward declaration in a stayed header?
5. **E2 and the render harness.** E2 survives `relocate_render` because only the converged round renders. Should the harness render every round, or check that `block_refused` blocks write no wrap? Give a test that kills E2 there.
6. **Mutants.** Re-run E1–E4, F1–F9 and G1–G7. Confirm G2 and G3. Add up to 6 of your own aimed at Q1–Q3, for example:
   - the narrowing widened to "any reading reads it as a mover";
   - SF-E1's root move not applied for the N2 path;
   - `check_ties` checking only one direction.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.**
   - `slip_reduce --test fold`;
   - `slip_refactor --test relocate_fold` and `--test relocate_render` (with `SLIP_REQUIRE_ALL=1`);
   - `slip_model --test migrate`;
   - `slip_cli --test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_refactor --test relocate_render`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-175f`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Compile every image with `clang++-19 -std=c++20 -fsyntax-only`.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-175/f/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and clang's results for every reading;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check e's items;
- answers to Q1–Q7, with your recommendation on the narrowing and on SF-E1;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-175/f/findings.md`.
