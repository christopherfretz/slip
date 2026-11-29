# Re-check of WP-180 fix round 4 (guard-skipped inclusions in the ownership walk; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-180 makes ownership verification sound when a conditional group is skipped in the observer's TU but would be entered in a dependency's own build. The case: a read-only dependency header's `#if` reads a macro that owned code controls, so the dependency can bake in types other than the ones the observer sees. `<order>` must then be indeterminate, never determinate.

**A wrong answer** is either of these:
- a determinate verdict, or a run `Verified`, for a type the dependency was compiled differently against;
- a file or entity wrongly taken as owned.

Over-refusal is acceptable, but count it.

Fix round 4 was done by an Opus implementer here. Treat its claims as claims.

## Read
1. `docs/wp/WP-180.md`, "Fix round 4", and the coordinator's deferral ruling. `spec/landed/verify/WP-180.md` §9 and §10. `spec/verify.md` §2.1, §8 and §9.2. `spec/digest.md` §3.4.
2. **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-180/d/findings.md`:
   - WA-D1: the deferral drops the only witness TU's skipped-group cause;
   - WA-D2: `_Pragma`;
   - SF-D1 to SF-D5;
   - N-D4;
   - M2, the WP-172 integration.

   Its probes and `switch.py` are in `.build/review-180/d/`.
3. The FR4 brief, `.build/impl-180-fr4/brief.md`, and its mutation logs in `.build/impl-180-fr4/mut/rt/` (`switch4.py`).

## The unit
- Neon's branch `wp/180-skipped-inclusions-ownership`, head `abb1dc8ea`: FR4, plus a merge of main `7f690eccf`. That main includes WP-188's G-str parse options, and the merge had a semantic conflict in `verify_job.rs`.
- The coordinator runs the full gate separately.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d`, detached at `abb1dc8ea`. It is yours alone.
- **The round:** `git diff 5f8d4f337 4ff35e199 -- crates spec docs xtask`.
- **The merge:** `git diff 4ff35e199 abb1dc8ea -- crates/slip_cli/src/verify_job.rs`. The implementer added `pp_record |= !rules.is_empty()` after `job_parse_options_for` in `post_walk` and `overlay_walk`, and changed `overlay_again`'s `=` to `|=`. It kept the rule out of `job_parse_options_for`, because step 4 walks the pre-image under no rules.

## The implementer's claims
- **MF-D1.** `run_decided` puts the causes it drops in `Output::ownership_pending`. The verify job writes them from step 1's walk, under a non-empty table only, as section 44 of the post shard.
  - Section 44 is critical, so older readers refuse. Digests are unchanged, and a shard without the section is byte-identical.
  - The run becomes `not_verified`, with the opener's location. The observer's own verdict is unchanged.
  - Every consumer reads it through `slip_verify::run::Report`:
    - `slip verify`;
    - `slip check`;
    - `slip transform`'s conclusion;
    - `slip apply`'s permits;
    - the xtask oracles.
  - "No other dropped causes exist: `OwnedState::pending` holds only the two skipped-group causes."
- **SF-D1** (d07b → `skipped-w01`) and **SF-D2** (`walk/late-first-match` in every build).
- **SF-D3** (`NO_RECORD`), **SF-D4** (e09 → `skipped-w02`; M_mapkey_note kept, its mutant survives), **SF-D5**, **N-D4** and **M2**.
- **d04/d04c:** accepted over-refusals. The observer never re-enters the guarded header.
- **`-D` on the command line gives Verified.** This is named limit (iii), and the implementer says a reviewer may see it as the same hole.

## The questions
1. **MF-D1, closed as a class?** The class: a cause that the walk drops never reaches a run-level verdict.
   - Re-run x1, x1b and x1c, and every one of re-check d's WA-D1 probes, in both observer orders.
   - Then go past them:
     - the witness TU's shard is `failed` or skipped;
     - the witness TU is outside `--only` or `--limit`;
     - two witnesses, one of which is resolved;
     - the pending entry in a TU whose observer has no job;
     - a run read back from a store written by an older Slip;
     - an observer whose shard is reused from the cache.
   - Is every consumer listed above really reached? Is there a consumer that reads shard verdicts directly and skips `Report`? Look for one, including the script API and `slip declare`.
   - Is "no other dropped causes" true? Audit every place the walk or `run_decided` drops, defers or filters a cause.
2. **Limit (iii), `-D`.** Build the pair. Is it the same hole as WA-D1? Is it reachable in the migration's use, where a compilation database carries `-D` flags per TU and owned code can set a macro that a dependency also reads through `-D`? Say whether it should stay a named limit or be fixed, and give the cost of a fix.
3. **The merge.**
   - Is `pp_record` on wherever ownership is read, on every post and overlay path?
   - Do G-str's options survive unchanged?
   - Does step 4 stay without the record?
   - Build a case under rules with no relaxed site, and one with a relaxed site, and check both verdicts.
4. **SF-D1 to SF-D5 and M2.** Check each against its finding. For M2, do `owned_lists` mark the lists incomplete under the real cause names, through `slip declare`, end to end?
5. **Mutants.**
   - Re-run `switch4.py`'s set and re-check d's.
   - Add up to 6 of your own aimed at Q1 to Q3. For example:
     - section 44 written but not folded by `Report`;
     - the section written only when the observer's own verdict is determinate;
     - the pending set cleared on a cache hit;
     - `pp_record |=` back to `=`.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest --test rules`, `--test inert`, `--test owned_lists` and `--lib`;
   - `slip_cli --test verify`, `--test gstr`, `--test rebuilt`, `--test ownership_observers` and `--test pitfalls`;
   - `slip_verify --lib`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test rules`.
- Check C++ probes with `clang++-19 -std=c++20 -fsyntax-only`, and with `-E` where a condition's value matters.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-180e`, and remove it at the end by its fully written path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-180/e/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check d's items;
- answers to Q1–Q6;
- the over-refusal count;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
