# Re-check of WP-188 fix round 1 (G-str, an edited argument that is also stringised; `OVLY` 2; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking neon's fix round 1 of WP-188 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-188 builds G-str on WP-187's relaxed-pair core. Macros such as `EXPECT_EQ(a, b)` and `assert(e)` both substitute an argument and stringise it (`#e`). Requalifying the argument changes the string. With G-str, `slip verify` accepts exactly the string change the edit explains (`crates/slip_digest/src/relax_str.rs`, `OVLY` 2 in `slip_model`/`slip_apply`).

This is trusted base. **A string change that the edit does not explain, accepted, is a wrong answer. So is an accepted string that hides a binding change.**

## Read
1. **The review this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-188/findings.md`:
   - WA1/MF1: the separator beside a marked run is never written;
   - MF2: condition 4 (alignment) has no killing test;
   - SF1–SF3 and N1–N4.

   Its pairs, probe `zz_r188.rs` and mutant script `mut.py` are in `.build/review-188/`.
2. `docs/wp/WP-188.md` on the branch, with neon's FR1 handback.
3. The note `docs/design/notes/m4-trusted-base-gaps.md` §4.2 and §4.4, `spec/digest.md` §9 condition 5, and `spec/verify.md` §4.4 and §8, as amended.

## The unit
- PR #44, branch `wp/188-gstr-ovly2`, head `64aaa794`. It holds main `05e5322a`, whose code is main's current code (main `d3740ce0` adds only a WP doc). Neon reports a green full `cargo xtask ci` on that head. That is the gate; do not run it.
- Review the round with `git diff f1cf4787 64aaa794 -- . ':!kiln'`, minus main's changes.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-188`, detached at `64aaa794`, Kiln at the pin `040bc36bf`. It is yours alone.

## Neon's claims
- **WA1/MF1.** `eval_string_site` now writes every separator outside a marked run: before a marked run, between two adjacent marked runs, and after one. Only separators inside one marked run are absorbed. 40 variants in `gstr_wa1_separator_beside_marked_run_variants`, all as expected.
- **MF2.** `gstr_mf2_alignment_line_splice_and_ucn` (G4, a UCN pair, C8 `leg\⏎acy::f`) kills the alignment mutant.
- **SF1.** `gstr_sf1_kills_r1_r2_r3_r7` kills R1, R2, R3 and R7. G5 is argued equivalent (proof in `spec/landed/verify/WP-188.md` §6).
- **SF2.** KG5 alignment on real code: 219/219 aligned (libstdc++ headers, fixtures, Kiln stringize tests).
- **SF3** and **N1–N4**: done.

## The questions
1. **Is WA1 closed as a class?** The class: bytes next to, or between, marked spans that the comparison does not see. Re-run the first review's pairs A1, A2, A5 and its probe. Then go past neon's 40:
   - a marked run at the very start or end of the stringised argument, with a space or a comment added or removed between it and the `(` or `,` of the macro call (outside the argument);
   - two marked runs separated by a line splice, a comment holding a newline, or a `/**/` with no space;
   - a marked run inside a nested macro argument that is stringised at the outer level only (`#define S(x) #x`, `S(F(legacy::f))`);
   - an edit whose span ends exactly where the next markable span starts, and one whose span contains a separator and part of the next token;
   - a forged overlay that makes a marked span and a literal span overlap by zero bytes on both sides.
2. **Did the fix lose anything?** Writing the separators may refuse honest pairs. Build honest edits a real requalification makes (`legacy::f` → `acme::f` in `ASSERT`, `EXPECT_EQ`, `assert`, gtest's `EXPECT_TRUE(x) << "msg"`) with and without spaces, and say which, if any, are now refused.
3. **G5's equivalence proof.** Read it, and try to break it: a partly covered token whose run still aligns at both ends (a token covered at the start by one span and at the end by another).
4. **SF2's count.** Is 219/219 measuring the right thing? Does it count arguments the relaxed path actually reaches, and does it include any argument with a marked run next to a separator?
5. **Mutants.**
   - Re-run the first review's mutants (`mut.py`), neon's table, and the note's §6.3 list.
   - Add up to 6 of your own aimed at Q1 and Q3. For example: the separator written before a marked run but not after; the separator between two adjacent marked runs absorbed; the alignment check limited to the first token.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.** Run `slip_cli --test gstr`, the `slip_model` and `slip_apply` overlay tests, and `slip_digest --lib`. Find the target names in the handback.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-188 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_cli --test gstr`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-188b`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Check every pair with `clang++-19 -std=c++20 -fsyntax-only` on both sides, and `-E` where the string matters.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-188/b/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with the pair, clang's `-E` result and Slip's;
- must-fix, should-fix and notes, each with file:line;
- the status of each of the first review's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a reproduction.
