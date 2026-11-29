# Targeted re-check of WP-126 fix round 2 (friend forms and spelling in the digest; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-126 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-126 digests friend declarations and their spelled heads (`crates/slip_digest/src/own_spelling.rs`, `templ.rs`, `types.rs`) so that a change in what a friend grants or names makes the unit differ. It is trusted base: **a wrong `equal` (clang rejects a side, or meaning changes, and Slip says equal) is a wrong answer**; an over-refusal (`differ` on a valid, meaning-preserving requalification) is must-fix, because the namespace migration requalifies friends.

Read the second review: `/Volumes/AgentWork/slip-helper/.build/review-126/b/findings.md` (WA Kiln-rooted n1–n5 → pending pairs; MF over-refusal o3/o3c/o8 and `q2_ttp_nested_default`: nested TTP heads written in unit form and absolute depth; SF1 `EVERY_SPEC` guard; SF2 WA1b dead argument; notes; mutation table incl. B2). Probes are pair dirs in `.build/review-126/b/probes/` (side B with `-DB`), logs `b/run*.log`.

## The unit
- PR #23, head `1c2b2226` (holds main `2400ecec`). Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b`, detached at `1c2b2226`, yours alone. The coordinator gates the full ci separately.
- The round: `git log --oneline d94da93c..1c2b2226` and `git diff d94da93c 1c2b2226 -- crates spec docs` minus main's changes. The main merges `cf457183`, `8e0a2f24` resolved conflicts in `types.rs` (WP-126's `head_depth_base.is_none()` memo bypass with WP-156's `op_refs`) and `rename.rs`; read both resolutions.
- Neon's claims: the MF fixed (key mode for nested heads, relative depth; mutants `MF-nested-key-mode`, `MF-relative-depth`), B2, SF1, SF2 killed; n1/n2 pending pairs; a 17-pair sweep on 6 axes; and one cross-cutting finding pinned `# pending`: `equal/_/wp126-sweep-concept-requires-requalify` (requalifying a namespace-scope friend class template with `requires C<U>`; Kiln's `written_refs` attaches `C` to `N::X`'s friend redeclaration on side A but `N::S` on side B).

## The questions
1. **MF closed?** Re-run o3, o3b, o3c, o8, `q2_ttp_nested_default` and the controls (o1, o2, o2b, o4–o7, o3d): all equal where clang accepts both and meaning is unchanged. Then attack the class: nested TTP heads 2 and 3 deep with and without defaults; a friend head deeper than the target by 2 levels; a member template of a class template of a class template; a variadic TTP; a TTP with a requires-clause; partial specialisation friends; each inside a macro and through `#include`. Does relative depth ever make two genuinely different heads equal (a wrong `equal`)? Build at least 4 pairs where heads differ only in depth or nesting and clang rejects one side.
2. **The memo bypass in `types.rs`** (`head_depth_base.is_none()`): is the memo still correct when it is bypassed and when not — could a cached digest computed at one depth base be reused at another? Probe it.
3. **The sweep's pending finding (Kiln?).** Reproduce `wp126-sweep-concept-requires-requalify` and decide: is Kiln's `written_refs` holder for `C` wrong (a Kiln defect — then give a minimal standalone reproduction for the Kiln agent), or is Slip reading it wrongly? Is `# pending` right, or does it hide a wrong `equal` that should be refused now (fail closed)? If the meaning can change while Slip says equal, it is a wrong answer.
4. **SF1, SF2, n1/n2.** SF1: an `EVERY_SPEC` without `DEPENDENT` row is indeterminate (test it with a synthetic row if Kiln can't produce one). SF2: documented or refused. n1/n2 are pending with `needs: kiln` and the spec/comment text is corrected (Kiln's #967, WP-3733+3737, now checks friend heads; is it at Slip's pin? It is not until WP-191 and the next pin move — just confirm the pairs will un-pend then).
5. **Mutants.** Re-run B2, R2, R3, WA1b and at least 3 of neon's 5; add up to 6 of your own aimed at questions 1–2.
6. **Regressions.** `slip_digest --lib`, `--test wp126`, `--test friend`, `--test operands`, `--test tables`, `--test indeterminate`; the `wp149` rename test (`slip_cli`).

## Method
- Narrow tests only: `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p <crate> --test <target>`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes: pair dirs under `/Volumes/AgentWork/slip-helper/.build/review-126/c/probes/`; any copied into the worktree are prefixed `zz_` and deleted by explicit path at the end. Check each with `clang++-19 -std=c++20 -fsyntax-only` both sides.
- Mutants one at a time, reverted with `git checkout -- <file>`. `git status --short` empty at the end, apart from `kiln`. A private `SLIP_TEST_ROOT` under `/build/slip-helper/` (remove it after).

## Host rules
- Source env.sh in the same command as cargo. No release builds, no full gate, no corpus runs. Never `pkill`/`killall` by pattern. No `rm` of globs or variable-rooted paths. No `git stash`, no commits, no push, no hard links. Never run a test binary bare.

## Final message
A verdict line (merge as trusted base, or not). Findings ranked: wrong-answer; must-fix (over-refusal of a valid requalification included); should-fix; note. Each with file:line, a pair, clang's result, and a fix. Each second-review item's status, the mutation table, Kiln findings with standalone reproductions. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-126/c/findings.md`; if writing is refused, put the whole text in your final message.
