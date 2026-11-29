# Re-check of WP-208 fix round 1: `walk/depth` independent of memo warmth (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking neon's fix round 1 of WP-208 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-208 makes `walk/depth` (the `DEPTH_LIMIT` 200 abort) independent of memo warmth, walk order, `#include` order and worker count. Every depth-guarded memo stores `(value, intrinsic_height)`. A warm entry is used only if `depth + height <= DEPTH_LIMIT`; otherwise the walk goes cold.

The first review found no wrong answer, but MF1: exponential time on shared DAGs past `DEPTH_LIMIT`, because aborted results were not memoised across key boundaries. FR1 adds per-walk, depth-keyed abort memos.

This is on the hot path of every digest, and the flake it fixes reddens main's gate. **A wrong answer is any of these:**
- a digest, key or cause that depends on walk order, memo warmth, `#include` order or worker count;
- a key that was determinate and correct on main and is now different, on code that never comes near the limit;
- a determinate key where a cold walk gives `walk/depth`;
- an abort-memo hit whose replayed side channels (`left_out`, `op_refs`, `local_uses`, `local_names`, `rule_use`, `record_parents`) differ from the cold walk's.

Exponential or super-linear time on a realistic shape is must-fix.

## Read
1. **The review this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-208/findings.md`: MF1, SF1 view_cause, SF2 survivors O2–O8, SF3. Its probes, dumps and logs are in `.build/review-208/`.
2. `docs/wp/WP-208.md` on the branch, including neon's FR1 handback; `spec/landed/digest/WP-208.md`; `spec/digest.md` §12.1, the height rule and abort-memo invariance.

## The unit
- PR #48, branch `wp/208-deterministic-walk-depth`, head `fd315ab71`, which is `f38b88a00` plus a clean merge of main `a3599faf9`; that main merge changes only one line, a release-build fix in `compose.rs`. Neon reports a green full `cargo xtask ci` on `f38b88a00`, and the coordinator gates the merged head, so do not run ci.
- The round is `cd4814555`. Review it with `git diff ae62f84cf cd4814555 -- . ':!kiln'`.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208`, detached at `fd315ab71`, with Kiln at the pin. It is yours alone.

## Neon's claims
- **The abort memos.** Abort memos cache only pure `DEPTH_LIMIT` aborts. That means `aborts` bumped, `cycle_aborts`, `node_aborts` and `self_rooted` unchanged, `use_memo`, `!cx.tainted`, and no probe override.
  - The memos are `key_abort_memo`, `abort_memo` (moved out of `TypeState`, no longer cleared at `type_nesting == 0`), `UnitState::abort_types`, `ExistingState::{probe_u_abort, listed_abort, existing_abort}`, `content_abort_memo`, `const_abort_memo` and `const_abort_memo_by_value`.
  - In probe mode they are swapped with `ProbeMemos`.
  - Every hit replays `aborts += 1`, `max_depth`, and the side channels.
- **The invariance proof:** by strong induction on `DEPTH_LIMIT - d`. A pure abort is a function of `(x, m, d)` and the configuration.
- **Memory:** at most 201 entries per distinct key.
- **Timings:** cases (a)–(d) are each well under 3 s at n = 600, where they were more than 40 s at n ≈ 66. Linear 3,000 uses of `W^66` take 0.276 s; main takes about 0.27 s.
- **Variants:** 7 shapes × {199, 200, 201} × names on/off × 4 `#include` orders × warm and cold `query::Keys`, all byte-identical.
- **SF1–SF3** are done. The `NODE_LIMIT` warmth dependence is logged as an open limit.
- **Mutants:** 15 of 15 killed. The oracle loop passed 200 of 200.

## The questions
1. **Is the proof sound?** Read it against the code, not against the summary.
   - Is every input that decides an abort's result in the key `(x, m, d)` or in the immutable configuration? Look for mutable walk state read inside a depth-guarded call:
     - `cx.tainted`;
     - `Ctx::local_names`;
     - the probe override;
     - rule state;
     - `existing` lists;
     - the unit being walked (`UnitState`);
     - `in_rewalk`.
   - Is a memo keyed per walk, and never shared across units or TUs where the context differs?
   - "Pure" excludes cycle and node aborts. Can a call that hit `NODE_LIMIT` deep inside, and was then cut off by `DEPTH_LIMIT` above it, be stored as pure?
2. **Side-channel replay.** For each memo, list the side channels a cold aborted walk writes, and check that the hit replays exactly those. Then build cases where they differ:
   - a `rule_use` on a class reached only inside the aborted part;
   - a `record_parents` entry;
   - an `op_refs` entry from an operator inside the aborted part;
   - a local name.

   Compare the full shard dumps, warm against cold. Use the earlier review's `dump_hook.rs` approach.
3. **Order independence, again.** Re-run the earlier review's order-independence harness: head 0 problems against main 105k. Then add your own:
   - a TU where the same deep entity is reached first under `names: true` and then under `names: false`;
   - a probe walk first and then a real walk;
   - two TUs sharing a header in two worker orders (`-j 1` against `-j 8`);
   - the `existing` lists given and not given.
4. **Cost.**
   - Re-run (a)–(d) at n = 66, 600 and 2,000. Is the growth linear in n?
   - Re-run the linear `W^66` shape.
   - Measure peak RSS for (b) at n = 2,000. The bound "entries × 201" can be large: is it, in practice?
   - Measure a debug `lib/Support` sample (5 TUs) against main, CPU and RSS.
   - No release builds; the coordinator measures release.
5. **`NODE_LIMIT`.** Is the remaining warmth dependence reachable by real code? Build one case where a key differs by warmth through `NODE_LIMIT`, if you can. If you can, say whether it is a wrong answer (a determinate key that differs), or a cause-only difference.
6. **Mutants.**
   - Re-run neon's 15 and the earlier review's survivors.
   - Add up to 6 of your own aimed at Q1 and Q2. For example:
     - the abort memo storing cycle-tainted results;
     - one side channel not replayed;
     - `const_abort_memo_by_value` ignoring `local_names`;
     - the memo not swapped in probe mode.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.**
   - `slip_digest --lib`, `--test depth_dag`, `--test rules`, `--test equal`;
   - `slip_cli --test pitfalls`;
   - the oracle test in a 50-run loop.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test depth_dag`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-208b`, and remove it at the end by its fully written path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-208/b/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and the two outputs;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of the first review's items;
- answers to Q1–Q7, with the timings and RSS figures;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
