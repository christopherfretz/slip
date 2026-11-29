# Targeted re-check of WP-206 fix round 2 (a faster gate), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-206 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-206 makes `cargo xtask ci`, the gate every merge rests on, faster: a parallel jobserver-aware test runner, sharding, and a dependency opt-level. **The one thing that must not happen:** the gate says `ok` when a test failed, crashed, was killed, hung, or was silently not run, or the gate runs fewer tests than before.

## Read
- The first review, `/Volumes/AgentWork/slip-helper/.build/review-206/findings.md`.
- The FR1 re-check this round answers, `/Volumes/AgentWork/slip-helper/.build/review-206/b/findings.md`, with probes in `b/zz_probes/`. Its items are MF-A and SF-A to SF-E.
- `docs/wp/WP-206.md`, including neon's FR2 handback.

## The unit
- PR #36, head `1711b5c4`, which holds main `43cec8fc`. Neon reports a full ci ok in 498 s.
- The round is `git diff e0c6c5f3 1711b5c4`, minus main's changes. It has two commits:
  - `312da604`, a shared ETXTBSY spawn-retry helper in `slip_exec`, used at every test write-then-exec site;
  - `1711b5c4`, StepEnv isolation, SIGHUP/SIGQUIT plus a sweep, required-features, `SLIP_CI_EST_RSS_KB`, and Child cargo steps.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206c`, detached at `1711b5c4`. It is yours alone.

## The questions
1. **MF-A closed as a class?**
   - Re-run the FR1 re-check's environment table: bare `env -i`, under `env.sh`, with the runner var set to `/bin/true`, with `SLIP_TEST_RSS_CAP_KB=0`, and with `SLIP_CI_JOBS=0`.
   - Every in-process `ci::run` test must pass in every row.
   - Grep for any other read of ambient environment, cgroup, HOME or MAKEFLAGS on the in-process path.
   - Do the tests write only under `SLIP_TEST_ROOT`?
2. **SF-A to SF-E.** For each item, give its status:
   - SIGHUP and SIGQUIT: no token leak, the step fails;
   - required-features targets: skipped and reported, never silently dropped when the feature is on;
   - cap 0 means off;
   - the schedule reads `SLIP_CI_EST_RSS_KB` (2 GiB), not the kill cap;
   - O1 and O5 have tests.
3. **The ETXTBSY helper (`312da604`).**
   - Is the retry bounded?
   - Does it retry only on ETXTBSY?
   - Can a retry hide a real failure, for example a binary that is not executable, or a missing file?
   - Is every write-then-exec test site using it? Grep `crates/*/tests` and `xtask/tests` for `Command::new` on a path the test just wrote.
4. **Same tests, same verdicts.** Repeat the binary-and-count equivalence for the `test` and `kiln` steps against main `43cec8fc`, using `--no-run --message-format=json` and `--list`, not a full gate. Any binary dropped or changed is a wrong answer.
5. **Mutants.**
   - Re-run the FR1 re-check's O1 and O5.
   - Add up to 4 of your own aimed at Q1–Q3:
     - in-process reads the ambient runner var;
     - SIGHUP not handled;
     - required-features skip always on;
     - the ETXTBSY retry also retries on ENOENT.
   - Revert each with `git checkout -- <file>`.
6. **Regressions.** Run `cargo test -p xtask` and `-p slip_exec`, plus `slip_cli --test pitfalls`.

## Method and host rules
- Narrow commands only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p xtask`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-206c`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-206/c/`, then delete the originals by explicit path.
- If you test the jobserver, use a private FIFO. Never drain or close `/run/slip/jobserver.fifo`.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- `git status --short` must be empty at the end.

## Final message
Your findings document, as text:
- the verdict (merge or not);
- wrong answers, each with a reproduction;
- must-fix, should-fix and notes;
- the status of each FR1 re-check item;
- answers to Q1–Q6;
- the mutation table.
