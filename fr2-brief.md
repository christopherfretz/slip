# Implement WP-208 fix round 2 (deterministic height-checked depth memos; TRUSTED BASE): the abort memos

(model: opus; 2026-11-29)

Neon wrote WP-208 and fix round 1 (PR #48, branch `wp/208-deterministic-walk-depth`, round `cd4814555`, head `fd315ab71` which holds an older main). Round 2 is yours (policy b).

Re-check b confirms FR1 fixed MF1 (cost is linear), SF1 and SF2, and the first review's order harness is clean (0 problems). But FR1's new **abort memos** introduce two wrong answers absent on round 0 (`ae62f84cf`), and four of the re-check's mutants survive.

**The bug class:** a memo hit does not reproduce exactly what the cold computation would have produced at that query: the digest and cause, AND every side channel the cold walk writes (`rule_use`, `record_parents`, `local_names`, `left_out`, `op_refs`, `local_uses`, `content_operands`, `content_emits`). Any difference makes a result depend on order (`#include` order, declaration order, worker count).

## Read
- **The re-check:** `/Volumes/AgentWork/slip-helper/.build/review-208/b/findings.md`. Its probes are `zz_208b.rs` (public API), `zz_208b_keys.rs` and `zz_208b_value.rs` (internal), with scripts and logs, in `.build/review-208/b/`.
- `docs/wp/WP-208.md`, `spec/digest.md` §12.1.

## The worktree
- `/Volumes/AgentWork/slip-helper/slip/.worktrees/wp-208-fr2`, local branch `wp/208-fr2` at `fd315ab71`. It is ready.
- **Step 0:** `git fetch -q origin && git merge --no-edit origin/main` (main is `4578dd1ea` or newer: WP-122, the Kiln pin `fd3b10ed0`, WP-180, maybe WP-150 follow-ups). Then `cargo fmt --all` and `cargo build --workspace --all-targets`; report any semantic conflict (180 added `Options::reach_net`, `Input::inclusions`, `walk::run_decided`'s `record_reach`).
- Commit each ruling as it is done. **Do not push.**

## The rulings
1. **MF-A (WA1): the constant abort lookup in computing mode uses the wrong depth** (`value.rs:1127` against `:1175/1227`).
   - Carry `compute()`'s `d_outer` in `Ctx` and look up `(i, cx.d_outer)`. A hit counts as an abort, so the parent becomes a pure abort, not a clean entry.
   - Never return `OUT_OF_ORDER` for a child that `todo` skipped because of `has_const_abort`.
   - Fix the cold walk too: with no warm-up, `c2` gives `value/order` at depths 193–195 where `walk/depth` is right. Explain why and fix it.
   - Test (non-`zz`): a three-level constant chain at every depth 0–200, cold against warm, by symbol and by value; and the `#include`-order public reproduction for m = 14..20.
2. **MF-B (WA2) and SF-B: replay every side channel on every abort-memo hit.**
   - Each abort-memo entry (key, type, constant, content, probe) stores the side-channel effects of the cold computation that produced it, and a hit replays them in the order the cold walk would. For `rule_use`: the mapped key as passed to `rule_use::map`, `unmapped`, `in_owned_view` or `in_dep_view`, or a forget.
   - Put the `in_rewalk == 0` guard on every abort-memo **store**, not only `key_abort_memo`'s.
   - If a side channel cannot be replayed exactly, do not serve that memo while the channel is collecting, and say what that costs on case (a)–(d) and lib/Support.
   - Fix `spec/digest.md` §12.1 so its claim ("without altering clean accounting") is true and says how.
   - Tests: the `rule_use` reproduction (between / control / after, m = 64, stars 1 and 2) gives `direct: 2` in every order; a `record_parents` variant; nested keys inside a type, a constant and a content hit.
3. **SF-C: `content_operands` and `content_emits` must not depend on which depth wrote last** (`decl.rs:99-101, 122-124`, read at `units.rs:817`). Choose: write them only from a depth-0 or clean computation, or key them by entry depth. Say which and why, and test two different deep entry depths in both orders.
4. **SF-A: pin the survivors.** Non-`zz` tests that kill X2 (`local_names` replay, `value.rs:1100`), X4 (`node_aborts` exclusion, `types.rs:210-212`), X5 (the computing-mode constant lookup) and X6 (the `in_rewalk` guard).
5. **SF-D:** document in §12.1 that "entries × 201" is the practical figure, with the measured constants.
6. **The order harness:** extend the every-memo cold-vs-warm harness so it compares every side channel listed above, not only digests and causes, and run it with rules and `existing`. 0 problems.

## Variants (required; list each in the handback with its result)
Search the class yourself: every memo (abort or clean) and every side channel. For each memo × side channel pair, show it is replayed exactly, not written by the memoised computation, or the memo is not served while it collects. Then the public probes: `#include` order, declaration order, `-j1` against `-j8` on the first review's 8-TU fixture (byte-identical store files), names on against off.

## Mutants
- Re-run re-check b's table (O1–O8, MK, MT, MV, M1, R10–R12, X1–X6). All must be killed.
- Add one per ruling: the lookup at the old depth; a hit skipping `rule_use` replay; the store guard dropped on the type memo; content operands last-write.
- Each must be killed by a non-`zz` test. Revert each with `git checkout -- <file>` after committing.

## Cost
Re-measure cases (a)–(d) and rewalk at n = 600 and 2000, and the lib/Support 5-TU sample against main (wall, CPU, peak and mean HWM). Digest counters must stay identical to main's.

## Method and host rules
- Every command is `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/wp-208-fr2 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo …`, in one command.
- Targets: `slip_digest` (`--lib`, `--test depth_dag`, `--test determinism`, `--test rules`, `--test api_keys`, `--test owned_lists`, `--test rule_use`, `--test equal`), `slip_cli --test pitfalls`, plus anything you touch.
- At the end, `fmt`, `clippy --workspace --all-targets -D warnings`, `xtask ci --step kiln` and `xtask lint` must pass, and the final runs must be unfiltered. Do not run the full ci.
- Run one cargo command at a time. Long commands run in the background with a foreground `timeout` wait. **Never end your turn while a command you need is running.**
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-208fr2`, and remove it afterwards by its full path.
- Never `pkill` or `killall`. No `rm` of globs or variable-rooted paths. No `git stash`, no push, no hard links, no release builds. Never run a test binary bare. The flaky `records::tests::counterfactual_oracle_*` is the subject of this unit: it must pass 50 of 50 at the end.
- Scratch goes in `/Volumes/AgentWork/slip-helper/.build/impl-208-fr2/`.
- Add "### Fix round 2 (Opus implementer, 2026-11-29)" to `docs/wp/WP-208.md`.
- Commit with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Final message
- the final hash, and `git log --oneline fd315ab71..HEAD --first-parent`;
- each ruling's status, and the memo × side-channel table;
- the variants with results; the cost table;
- the mutation table;
- anything you could not do or believe is wrong, said plainly. If a ruling is unsound, STOP and say why rather than implement it.
