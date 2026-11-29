# Review of WP-208: `walk/depth` independent of memo warmth (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-208 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-208 began as a flaky test: `records::tests::counterfactual_oracle_*` failed 2–9% of runs. Neon found two causes:
- the test helpers iterated a `HashMap` of views unsorted;
- underneath, a real trusted-base defect: every depth-guarded memo returned a warm entry even when a cold walk from the current depth would pass `DEPTH_LIMIT` (200). So the same entity could get a determinate key in one walk order, and `walk/depth` in another. That includes `slip digest` against `query::Keys`, and different `#include` orders.

The fix stores `(value, intrinsic_height)` in every depth-guarded memo. A warm entry is used only if `depth + height <= DEPTH_LIMIT`; otherwise the lookup walks cold. `Walk::abort_memo` is keyed by depth. There is also an O(1) namespace depth-abort (`depth_aborted_ns`).

This is on the hot path of every digest. **A wrong answer is any of these:**
- a digest, key or cause that still depends on walk order, memo warmth, `#include` order or worker count;
- a key that was determinate and correct before and is now different on code that never comes near the limit;
- a determinate key where a cold walk gives `walk/depth`;
- accounting (`rule_use`, `record_parents`, operands, emits) that a missed-then-rewalked entry corrupts.

## Read
1. `docs/wp/WP-208.md` on the branch, the whole handback, and `spec/landed/digest/WP-208.md`.
2. `spec/digest.md` on `walk/depth` and the memo rules (search for `DEPTH_LIMIT`, `walk/depth`).

## The unit
- PR #48, branch `wp/208-deterministic-walk-depth`, head `b35bbdb9`. It holds main `e12bc51f`, which is main's current code apart from WP-126, merged after it. Neon's full ci on that head is green.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208`, detached at `b35bbdb9`, with Kiln at the pin. It is yours alone.
- The change: `git diff e12bc51f b35bbdb9 -- . ':!kiln'`. Use `git log --first-parent` to find neon's commits.

## The questions
1. **Is the height exact?**
   - The stored height must be the largest depth reached below the entry in its cold walk, relative to the entry. Check every memo listed in the handback: `keys`, `owned_state.views`, `existing_state.probe_u`, `type_memo`, `type_memo_no_exc`, `unit.types`, `content`, `const_memo`, `const_memo_by_value` and `ProbeMemos`.
   - For each memo, look for:
     - a path that stores a value computed partly from another warm entry without adding that entry's height;
     - a height recorded after an early return;
     - a `max_depth` that is saved and restored wrongly around a depth reset to 0 (`own_spelling.rs:461`, `local.rs:630`);
     - a memo that is depth-guarded but was missed. Search for every memo in `slip_digest` that a recursive walk fills.
   - A missed memo is a wrong answer if you can build an order dependence.
2. **The miss-then-rewalk path.**
   - When a warm entry misses and the walk goes cold and aborts, what is stored? Does a clean entry get overwritten by an aborted one, so that a later shallow lookup gets `walk/depth` where a cold walk from there would be clean?
   - Is the aborted re-walk's accounting really discarded: rule hits, `rule_use`, `record_parents`, operands, emits, and override hits?
   - `abort_memo` keyed by `(raw, no_exc, depth)`: can it grow without bound on a deep input?
3. **Order independence, attacked.** Neon's tests cover namespaces, anonymous and inline namespaces, classes, template arguments, pointer types, and a mixed case. Go further:
   - alias templates and typedef chains near the limit;
   - `decltype` of deep expressions;
   - deep base-class chains;
   - default template arguments that refer to deep types;
   - a deep type reached first through a friend, then directly;
   - entities warmed in the dependency view and then read in the owned view, and the reverse (`owned_state.views`);
   - `existing` probes (`existing_state.probe_u`).

   For each, compare `slip_digest::digest`, cold `query::Keys` and warm `query::Keys` over at least 4 orders. Also compare `slip parse` shard digests at `-j 1` and `-j 8`.
4. **No change away from the limit.**
   - Which fixture expectations changed in this PR (`rules`, `own_lists`, `ownership_fold`, anything else)? For each, is it a correct change at the limit, or a test bent to pass?
   - The rewritten WP-144 tests: do they still test what WP-144 meant (the 16-toggle bound, the cf_all union)? Does each still kill R10, R11 and R12?
   - Is the digest of every existing fixture byte-identical to main, except those that reach the limit? Show it with a command: for example, every `differ`/`equal`/`rules` fixture's digest on both sides.
5. **Cost.** The coordinator measures release `lib/Support` RSS and CPU separately. You check the worst case:
   - Can the cold re-walk on a miss make a walk quadratic or exponential? For example, a deep chain where every level misses and re-walks everything below it, or a DAG of shared deep types.
   - Write a generated probe, run it in a debug build at main and at the head, and give the times.
   - Memory: how many bytes per memo entry did this add, and is there now a second copy of anything?
6. **Production claims.** The handback says production never iterates `views` or `keys` in hash order, and each TU runs single-threaded on its own `Walk`. Check both by reading the code, and say where you looked.
7. **Mutants.**
   - Re-run neon's M1 and R10.
   - Add up to 8 of your own, for example:
     - the height not stored for one memo;
     - `max_depth` not restored after a reset;
     - `abort_memo` keyed without depth;
     - `fits_depth` using `<` for `<=`;
     - the rewalk keeping its rule hits;
     - `depth_aborted_ns` returning early on a namespace that fits.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
8. **Regressions.**
   - `slip_digest --lib`, `--test determinism`, `--test rules`, `--test differ`, `--test equal`, `--test api_keys`;
   - `slip_cli --test ownership_fold`, `--test pitfalls`.
   - Run `records::tests::counterfactual_oracle_*` 50 times; it must never fail.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test determinism`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-208`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-208/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- answers to Q1–Q8, with times for Q5;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-208/findings.md`.
