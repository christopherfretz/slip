# Re-check of WP-180 fix round 3 (guard-skipped inclusions in the ownership walk; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-180 makes ownership verification sound when a conditional group is skipped in the observer's translation unit but would be entered in a dependency's own build. The case: a read-only dependency header's `#if` reads a macro that owned code controls, so the dependency can bake in types other than the ones the observer sees. `<order>` must then be indeterminate (cause `ownership/skipped-group-reads-owned-macro`), never determinate.

**A wrong answer** is either of these:
- a determinate verdict for a type the dependency was compiled differently against;
- a file or entity wrongly taken as owned.

Over-refusal is acceptable, but count it.

Fix round 3 was an Opus implementer's. Treat its claims as claims.

## Read
1. `docs/wp/WP-180.md`: Scope, the FR1 and FR2 sections, "### Fix round 3 (Opus implementer, 2026-11-29)", and "#### Deferral of the skipped-group causes (coordinator's ruling, 2026-11-29)".
2. `spec/landed/verify/WP-180.md` §9. `spec/verify.md` §2.1 rule (2), §8 and §9.2. `spec/digest.md` §3.4.
3. **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-180/c/findings.md`. Its supporting files are in `.build/review-180/c/`:
   - `probes/`, with the `rules-owned/zz_*` fixtures, `zz_review180.rs` and the `zz_cross_tu_c` patch;
   - `mut/` and `switch.py`;
   - `cost.sh`.
4. The FR3 brief, which holds the rulings: `/Volumes/AgentWork/slip-helper/.build/impl-180-fr3/brief.md`.

## The unit
- Neon's branch `wp/180-skipped-inclusions-ownership`, head `9cefb68a`. That is FR3 plus a merge of main `c0185a18`. Its full gate with main `fa4befd3` merged is green (`.build/wp180fr3-ci.log`).
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d`, detached at `9cefb68a`, with Kiln at its pin. It is yours alone.
- **The round:** `git diff 395a8f72 02694bb0 -- crates spec docs xtask`. These are the FR3 commits `cf8c51a6` to `02694bb0`, after its own main merges.
- **The last merge's resolution:** `git diff c0185a18 9cefb68a -- crates/slip_cli/src/worker.rs`. The `--owned` walk now turns on `pp_record`, because per-file ownership reads the inclusion rows. Without them every file is read-only.

## The questions
1. **WA-C1 (influence through read-only directives) closed as a class.**
   - Re-run re-check c's probes: r07, r07b, r07c and the cross-TU launder shape, in both orders.
   - Then go past them:
     - influence that leaves the walk's stack: an influenced definition used only after the influencing group closed, or across an `#include` boundary in both directions;
     - `#if` with `__has_include` or `defined` of an influenced name;
     - an influenced macro used only in a later `#elif` of a different chain;
     - an influenced `#include` whose header is reached again later, uninfluenced (include guard, `#pragma once`, `#import`);
     - `#include_next`;
     - `#line` and `#pragma` directives inside an influenced group;
     - a macro defined by `_Pragma("push_macro")` in an expansion;
     - a deep chain (20 levels) of read-only derivation.
2. **WA-C2 (`cleared_by_owned`).** Re-run s01b, s02b and s02d, and the controls s01, s02c, s02, s03 and neon's `wp180_sweep_axis2_macro_expansion`. Then try:
   - `push_macro` of a cleared name and `pop_macro` after an owned re-define;
   - an owned `#undef` reached only through a macro expansion;
   - `-U` together with `-D` on the command line, in both orders;
   - a name cleared by an owned file, then defined again by a read-only file inside a skipped group;
   - a name cleared in one TU and not in another, sharing a header.
3. **The deferral (`spec/digest.md` §3.4).** The skipped-group causes are pending until a rule matches.
   - Can a key the walk never maps or notes reach a verdict while the causes are dropped? Look at every route that keys an entity or a namespace after `apply_taints`. The implementer claims no source reaches the fallback.
   - Build a source that makes the first match late, so the whole-walk re-run runs. Check that the output is identical to the early-match walk.
   - Is `Walk::note_key` on dependency keys fail-closed in every case, or can a match on a dependency-only key be missed?
   - Is the debug assertion `Walk::note_match` the only guard in release? If so, is that a should-fix?
   - Check variant (c): a shared read-only `dep.h` across two TUs, where only one matches a rule.
4. **MF-C1 (cost).**
   - Re-run `cost.sh` (G2 at n = 4000 and 12000, G3 at n = 1000) and give the times.
   - Is `Inclusions::from_record` really `n log n`? Look for a remaining quadratic: per-name event lists that are sorted repeatedly, or `tu_loc_chain` uncached on a deep include stack.
   - Try a generated header with 10,000 names each `#define`d and `#undef`d 10 times.
5. **SF-C1 to SF-C5 and the spec.**
   - Quote the named limits as now written in §2.1, §8 and §9.2. Check the code against each.
   - Check that §9.2 no longer overclaims.
   - SF-C4: the harness's switch is now a predefine. Were the 28 expect files reverted? Is every fixture that stays indeterminate explained by its own shape?
6. **The merge's `pp_record` change.**
   - Is `pp_record` now on for every path that reads ownership: `--owned` map, verify, the script API and `slip migrate`?
   - Is there a path where ownership is computed without the record, so that every file is read-only?
   - If every file is read-only, is that fail-closed, or does it make a determinate verdict possible? Build the case.
   - What does it cost a plain `--owned` parse? Measure one `lib/Support`-size TU in a debug build, with and without.
7. **Mutants.**
   - Re-run c1–c8, neon's F_*, FR3's mutants, and D_nodefer, D_nofallback, D_nolate, D_nodepnote and D_opener.
   - Add up to 8 of your own aimed at Q1–Q3 and Q6, for example:
     - influence not propagated into an influenced inclusion;
     - `cleared_by_owned` cleared by a read-only `#undef`;
     - `note_key` skipped for namespaces in a dependency view;
     - `pp_record` off for `--owned`.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
8. **Regressions.**
   - `slip_digest --test rules` and `--lib`;
   - `slip_kiln --lib` and `--test snippet`;
   - `slip_cli --test rebuilt`, `--test ownership_observers` and `--test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test rules`.
- Check C++ probes with `clang++-19 -std=c++20 -fsyntax-only`, and with `-E` where a condition's value matters.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-180d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-180/d/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check c's items;
- answers to Q1–Q8;
- the over-refusal count;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-180/d/findings.md`.
