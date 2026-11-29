# Targeted re-check of WP-206 fix round 1 (a faster gate: parallel test binaries), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 1 of WP-206 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-206 makes `cargo xtask ci`'s `test` and `kiln` steps run test binaries in parallel under the shared make jobserver, instead of `cargo test`. The gate is how every merge is judged, so **a gate that passes while a test failed or was not run is a wrong answer**, and on this shared host a gate that oversubscribes memory, or leaks jobserver tokens, harms every agent.

Read the first review: `/Volumes/AgentWork/slip-helper/.build/review-206/findings.md` (no wrong-answer; MF1 up to 17 binaries at once, MF2 tokens leak on SIGTERM/SIGINT, MF3 the binary set fails open; SF1–SF5; notes; mutation table M1–M13; per-binary equivalence appendix). Its probes and logs are `.build/review-206/zz_*` (also `origin/review-probes/206`).

Rulings given for FR1: MF1 `N = min(SLIP_CI_JOBS default 4, memory.max / per-binary RSS cap)`, the jobserver an extra bound only, N printed; MF2 release tokens on signal; MF3 cross-check against `cargo metadata`, fail on malformed input, require a count above 0.

## The unit
- PR #36, head `e0c6c5f3` (holds main `2400ecec`). Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206`, detached at `e0c6c5f3`, yours alone. The coordinator gates the full ci separately (on this head, so it also exercises the new runner).
- The round: `git log --oneline 39c7ebf9..e0c6c5f3` and `git diff 39c7ebf9 e0c6c5f3 -- xtask crates docs spec` minus main's changes.
- Neon's claims (see its handback in `docs/wp/WP-206.md`): MF1 as ruled with a cgroup v1 fallback and `per_binary_cap = SLIP_TEST_RSS_CAP_KB*1024` (default 4 GiB), failing closed on invalid/0, measured peaks; MF2 via `slip_exec::signals` and process groups, killing and reaping grandchildren and returning all tokens; MF3 fail closed on malformed/truncated input, pipe errors, metadata errors, `build-finished: false`, 0 binaries, and every `test: true` target run exactly once (77/77 `test`, 84/84 `kiln`); SF1 runners from env and `.cargo/config.toml`; SF2 M13 killed; SF3 `RunnerSignal`; SF4 per-job scratch files plus a 60 s heartbeat; SF5 build-script env propagated, compile-only vars dropped; 10/10 mutants killed.

## The questions
1. **No test silently unrun or passed (wrong-answer class).** Re-run your equivalence: per binary, the same tests and the same pass/fail/ignored counts as `cargo test`, on both steps. Then try to make the gate pass wrongly: a binary that exits 0 after printing a failure; one that prints nothing; one that is killed between its last test and exit; a binary target with `test = false`; a duplicate binary name across crates; a doctest-only crate; a test binary filtered out by a feature; output with invalid UTF-8; scratch files colliding between two concurrent ci runs (two worktrees at once).
2. **MF1.** Re-run P7 (16-token private FIFO) and the shared-FIFO sampling: peak concurrent binaries and RSS, with N printed. Check `memory.max` parsing: `max`, a value smaller than one cap, cgroup v1 path, unreadable file. Is the default per-binary cap consistent with `scripts/env.sh`'s `SLIP_TEST_RSS_CAP_KB`?
3. **MF2.** Re-run P8 under SIGTERM and SIGINT, plus: a signal while the runner is waiting for a token; a signal during `cargo build`/metadata before any binary runs; SIGHUP; a second signal during cleanup; a child that ignores SIGTERM (is it SIGKILLed after a bound?). Count tokens in the FIFO after each and look for surviving processes (by explicit PID from `ps`, never by pattern).
4. **MF3.** Feed it truncated, malformed and partial metadata and message streams; a target present in metadata but whose binary is missing; an extra binary not in metadata. Each must fail the step, naming what is wrong.
5. **SF1–SF5 and notes:** each closed or open, with evidence. SF4: the heartbeat and scratch files are cleaned up after success, failure and signal; nothing is left under `SLIP_TEST_ROOT`.
6. **Mutants.** Re-run the first review's survivors and at least 4 of neon's 10; add up to 6 of your own aimed at questions 1 and 3.

## Method
- `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && …` in the same command. You may run `cargo xtask ci --step test` and `--step kiln` (they are the unit under test), one at a time, in the background with a foreground `timeout` wait loop on the log. Not the full ci.
- Use private FIFOs under `/build/slip-helper/zz-206b/` for token probes, never the shared `/run/slip/jobserver.fifo` for injected signals. Use a private `SLIP_TEST_ROOT` under `/build/slip-helper/` and remove it after.
- **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked, prefixed `zz_`; copy them under `/Volumes/AgentWork/slip-helper/.build/review-206/b/` and delete originals by explicit path. Mutants one at a time, reverted with `git checkout -- <file>`. `git status --short` empty at the end, apart from `kiln`.

## Host rules
- No release builds, no corpus runs. Never `pkill`/`killall` by pattern; kill only by explicit PID. No `rm` of globs or variable-rooted paths. No `git stash`, no commits, no push, no hard links. Never run a test binary bare except as the runner under test runs it.

## Final message
Findings ranked: wrong-answer (the gate passes when a test failed or did not run); must-fix (oversubscription, token leaks, fail-open); should-fix; note. Each with file:line, a reproduction and a fix. Include each first-review item's status and the mutation table, plus measured peaks. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-206/b/findings.md`; if writing is refused, put the whole text in your final message.
