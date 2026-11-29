# Re-check of WP-126 fix round 3 (friend forms and spelling in the digest; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 3 of WP-126 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-126 digests friend declarations and their spelled heads (`crates/slip_digest/src/own_spelling.rs`, `templ.rs`, `types.rs`, `operands/ledger.rs`) so that a change in what a friend grants or names makes the unit differ.

It is trusted base:
- **A wrong `equal` is a wrong answer.** That means Slip says equal while clang rejects a side or the meaning changes.
- **An over-refusal (`differ` on a valid, meaning-preserving requalification) is a must-fix**, because the namespace migration requalifies friends.

## Background
- **Re-check 2, which this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-126/c/findings.md`. It found:
  - MF1, the operand-unit over-refusal for namespace-scope friend class templates (`q3a`, `o2`, `o2b`, `r1`, `r2`, `e07`, `e07b`, ...);
  - SF1, the memo bypass being exponential (`fpow`);
  - SF2, the fix's safety-critical parts not pinned (M2, M3, M4b, M5, WA1b′);
  - n3–n5.

  Its probes are `.build/review-126/c/probes/` (side B is `-DB`), and its mutants are in `c/mut/`.
- **How re-check 2 found MF1:** the differ harness compares declared units only. Judge every equal claim in the **equal** harness.
- Fix round 3 was done by an Opus implementer here. Its handback is "Fix round 3" in `docs/wp/WP-126.md`. It claims:
  - **MF1a:** `FriendHeads` in `operands/ledger.rs` gives the names in a friend class template's head to the friend's unit.
    - Side A: the names held by the unqualified friend's redeclaration.
    - Side B: a name goes to the friend when its expansion location lies inside exactly one resolved `Class`-row friend's head. This uses expansion locations, for macros and `#include`.
  - **MF1b:** `write_friend_heads_key` sets `Walk::head_claims`, and the profile walk calls `operands::mark_in_head`, which covers concept-ids. The rule is stated in `spec/digest.md` site 9.
  - **SF1:** the memo is bypassed only for types with Kiln's dependent or instantiation-dependent bit. fpow n=22 went from 142 s to 22 ms; the timed test is `wp126_fr3_fpow_22_is_fast`.
  - **SF2:** M2, WA1b′, M4b, M5 and M4 are pinned. **M3 is called equivalent**: no `refs.rs` template-parameter write happens while a friend head's base is set.
  - **n3–n5:** pinned `# pending`, `needs: kiln` (#967).
  - **New over-refusal, not fixed:** requalifying a friend *function* template inside a class template differs. It is pinned as three pending equal pairs, `needs: slip`, and the cause is unconfirmed.
  - FR3-MF1b mutants are killed only by an operands pair (both sides get the same unit).

## The unit
- Head `972f22ca`, on neon's branch `wp/126-friend-form-and-spelling` (PR #23). It holds main `43cec8fc`. The coordinator gates it with current main merged, separately. Do not run the full ci.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b`, detached at `972f22ca`. It is yours alone.
- The round's own commits are `684e67a2` and `972f22ca`. Read them with `git diff 70820efe 972f22ca -- crates spec docs`.

## The questions
1. **MF1 closed as a class?** Re-run re-check 2's MF1 pairs in the equal harness. Then attack the class: names in a friend head that are attributed to the wrong unit, or to no unit.
   - Side B's rule is "expansion location inside exactly one resolved `Class`-row friend's head". Probe each of these:
     - two friends whose heads overlap in expansion location, through one macro that expands to two friend declarations;
     - a friend head written entirely by a macro argument;
     - a friend head in a header included twice;
     - an unresolved friend row next to a resolved one;
     - a name in the head that is *also* used in the class body.
   - Can any of these give a wrong `equal`? Build at least 4 pairs where the head's meaning changes (a different concept, a different constant, a different NTTP type) and clang accepts both sides. Each must differ.
2. **The SF1 bypass condition.** The memo is bypassed only for types with Kiln's dependent or instantiation-dependent bit. Can a type *without* those bits still digest differently by head-depth base, so that a cached digest is wrong? Consider:
   - a non-dependent type that names a template parameter through an alias;
   - `decltype` of a non-dependent expression in a template head;
   - a type that is dependent only through a default argument.
   Probe it; a reuse across bases that changes a verdict is a wrong answer.
3. **M3, argued equivalent.** Try to write a head that makes `refs.rs` write a template parameter while a friend head's base is set:
   - a friend template whose head names an outer template's parameter;
   - a friend in a member template;
   - a TTP friend.
   If you find one, M3 is a finding.
4. **The new friend-function-template over-refusal.** Find the cause, as far as reading allows, and say whether it is the same class as MF1 (names attributed to the wrong unit). Say how common it is in real code (look in `.corpus/llvm`'s libc++ headers for friend function templates inside class templates). Advise whether it should block the merge.
5. **Mutants.**
   - Re-run B2, M1–M5, WA1b′ and the FR3 mutants from the handback's table.
   - Add up to 6 of your own aimed at Q1–Q2, for example: the "exactly one" made "at least one"; expansion location replaced by spelling location; the bypass condition dropped to dependent only.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest`: `--lib`, `--test equal`, `--test differ`, `--test operands`, `--test tables`, `--test indeterminate`;
   - `slip_cli --test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test equal`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-126d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes: pair directories under `/Volumes/AgentWork/slip-helper/.build/review-126/d/probes/`. Any copied into the worktree are prefixed `zz_` and deleted by explicit path at the end. Check each with `clang++-19 -std=c++20 -fsyntax-only` on both sides.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a pair and clang's result on both sides;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check 2's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
