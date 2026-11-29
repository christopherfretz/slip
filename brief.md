# Review of WP-211: friend heads, the over-refusals of WP-126's re-check (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-211 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-126's re-check d (`review-probes/wp126d`) found no wrong answer, but found fail-closed over-refusals around friend declarations in the digest's operand units and own-spelling: MF-A, MF-B, MF-C, a head split by `#include`, unpinned guards D1 and D4, and friend function templates (Q4). WP-211 removes them. Its files are `crates/slip_digest/src/{operands.rs, operands/ledger.rs, own_spelling.rs}`, with fixtures.

This is trusted base. **Removing an over-refusal is where wrong answers come from: a pair the digest now calls `equal` while clang gives the two sides different meanings is a wrong answer.** Each newly admitted shape must be exactly as safe as the refusal it replaces.

## Read
1. `docs/wp/WP-211.md` on the branch: scope, deliverables and neon's handback.
2. WP-126's re-check d findings: `/Volumes/AgentWork/slip-helper/.build/review-126/d/findings.md`, with its probes in `.build/review-126/d/`. It is also on branch `review-probes/wp126d`.
3. `docs/wp/WP-126.md` "Fix round 3" and the merge section; `spec/digest.md`'s friend and operand-unit sections, as amended.

## The unit
- PR #52, branch `wp/211-friend-heads-over-refusals`, head `38ff6ab1`. It holds main `d3740ce0`, which is current. Neon reports a green full `cargo xtask ci` on that head. That is the gate; do not run it.
- The change: `git diff d3740ce0 38ff6ab1 -- . ':!kiln'`.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211`, detached at `38ff6ab1`, Kiln at the pin `040bc36bf`. It is yours alone.

## Neon's claims
- **MF-A.**
  - `operands::begin` skips `signature` on a redeclaration whose `ledger::redeclaring_friend` is `Some`.
  - `friend_form`'s `None` arm scans uninstantiated unqualified friend class template heads through `head_with_defaults`, with `scan_defaults` only when the lexical contexts agree.
- **MF-B.** In `own_spelling::friend_name`'s `None` arm, a friend made by instantiation uses `w.representative(t)` as its head declaration. The dependent-NTTP case is pinned `needs: kiln` (Kiln does not substitute `FriendForm::heads` when `prev == t`).
- **MF-C and the `#include`-mid-head case.** `FriendHeads` keys spans by a translation-unit path (`tu_path`), climbing macro expansions and include sites. `pick_unique_span` still fails closed on `(Some, None)`.
- **D1 and D4:** pinned.
- **Q4.**
  - A dependent `Function` row naming an undefined function template, with a non-dependent namespace qualifier naming `ctx(ft)`, takes the resolved branch only if `ctx(ft)` directly declares a matching template. "Matching" means not inline, not a hidden friend, not a using shadow, and the same relative-depth signature (`fn_template_relative_sig`).
  - The non-template unqualified-to-qualified case is pinned `needs: kiln`.
- 61 new pairs, 3 un-pended WP-126 fixtures, 15 differ pairs, 12 mutants killed.

## The questions
1. **A wrong `equal` in each newly admitted shape.** For each of MF-A, MF-B, MF-C, the include case and Q4, build pairs where the friend's meaning changes but the new code may still call them equal:
   - **MF-A:** skipping `signature` on a redeclaring friend. Can the friend redeclaration carry a meaning that the first declaration does not: a default template argument, a `requires`-clause, `noexcept`, or a different parameter name used in a default?
   - **MF-B: `representative(t)`.** Two specialisations whose friend heads differ, where the representative is the same. An explicit specialisation of the befriending class. A partial specialisation.
   - **MF-C: `tu_path`.**
     - Two friends whose `tu_path`s collide: the same macro expanded twice on one line, a macro inside a macro argument, and `__COUNTER__`.
     - The same header included twice, with and without a guard.
     - A friend head split across `#include` and `#define`.
   - **Q4: `fn_template_relative_sig`.**
     - Two templates that differ only in what the relative-depth key drops: the depth of an outer parameter, a default argument, `noexcept`, `explicit(bool)`, constraints on the template parameter instead of a trailing `requires`, and abbreviated templates (`auto` parameters).
     - Is "directly declares" right when the template is declared in an inline namespace *and* re-declared outside it?
     - What if `ctx(ft)` gets a matching declaration only later in the TU?

   Check each with `clang++-19 -std=c++20 -fsyntax-only` and `static_assert`, or run and print.
2. **The pinned `needs: kiln` cases.** Confirm the two Kiln behaviours with a reproduction each, and that the pending pairs fail closed today. The un-pended WP-126 FR3 fixtures: is each now right, not just passing?
3. **What else changed.** Does any existing fixture's digest change on either side? Compare the `equal`, `differ` and `indeterminate` outputs of main against the head, and list any difference.
4. **Mutants.** Re-run neon's 12, and add up to 6 of your own aimed at Q1. For example:
   - `scan_defaults` always on;
   - the representative used for pattern-level friends too;
   - `tu_path` without the include step;
   - the Q4 signature check ignoring the template head.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
5. **Regressions.** Run `slip_digest`: `--lib`, `--test equal`, `--test differ`, `--test indeterminate`, `--test operands` (if it exists), and `slip_cli --test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test equal`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-211`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-211/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with the pair, clang's result and Slip's;
- must-fix, should-fix and notes, each with file:line;
- answers to Q1–Q5;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
