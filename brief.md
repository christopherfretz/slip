# Re-check of WP-122 fix round 3 (the reach audit, Rule 13, the reach net; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 3 of WP-122 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-122 audits which expression nodes the digest reaches ("reach"). The reach net then makes any node the digest does not account for fail closed in the unit that owns it. `slip_digest` is trusted base. **A node whose change is neither digested nor refused is a wrong `equal` or a wrong `verified`.** An over-refusal is a should-fix.

Fix round 3 was done by an Opus implementer here. Treat its claims as claims.

## Read
1. **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-122/c/findings.md`.
   - Its items: MF2 (an unowned replacement accepted for an owned lookup), MF3 (an extent that spans two files), SF1–SF4 and the notes.
   - Its probes are in `.build/review-122/c/` (`probes/`, `dprobes/`), with its mutants in `mut/`.
   - Earlier reviews: `.build/review-122/findings.md` and `b/findings.md`.
2. The FR3 brief: `/Volumes/AgentWork/slip-helper/.build/impl-122-fr3/brief.md`. Its scratch, variant generator and mutation results are in `.build/impl-122-fr3/` (`gen_var.py`, `mut/results.txt`, `mut_table.md`).
3. `docs/wp/WP-122.md`, "Fix round 3"; `spec/landed/digest/WP-122.md`; `spec/digest.md` Rule 13; `spec/digest-kinds.md`.

## The implementer's claims
- **MF2 (P1):** an unowned replacement is accepted only if the lookup is unowned too, and a site-9 entry at that location was written into the owner's unit, an enclosing unit, or `<order>`. Otherwise only `same_exact_owner` in a non-templated unit is accepted.
  - The durable fix needs Kiln. A converted non-type argument is `ArgView::Value`, with no expression. It has been requested.
  - 71 orphans remain, by class: 19 noexcept, 16 declarator qualifier, 10 `_BitInt` width, 10 placeholder constraint, 8 explicit-instantiation template-id, 4 destructor name, 4 vector_size.
  - e12a, e12b and e12g are refused with Rule 13 off. e12d is not refused, but its change is reported.
- **MF3:** locator rows are keyed per inclusion, and an extent split across files is recorded one piece per inclusion. If the pieces cannot be computed, the locator is broken and the whole TU is refused. m5b now routes to `ns::S`, and O7 is killed.
- **Three more fail-open bugs, fixed:**
  - an explicit instantiation before the definition took the pattern's body lookups;
  - a declaration of several entities: Kiln gives them one `full` extent, so the first entity took every node. The locator now records each entity's `own` span, and a node in the shared part refuses every tied entity;
  - `FailedSubstSpans`, `ReachedFold` and `is_fold_expansion_copy` were keyed by file, and are now keyed per inclusion.
- **SF1–SF4, N1–N3:** done. The blessed table changed in three counts (2,175→2,171, 118→120, 211→213).
- **Gate counts:** 4,226 dirs, 0 unaccounted, 0 unowned, 0 TU-wide, 0 refusals.
- **Mutants:** 30 of 34 killed. RB8, F-skipbody and F-S3a are argued equivalent; MF3-no-inner-pieces is argued not observable. O2, O4, P2, MF2-nosite9 and MF2-site9-anyunit are killed only by `reach_gate_all_pairs`.
- **N2 cost:** the net adds 14–27% to digest peak RSS and 12–29% to digest time.
- **New, not investigated:** with `bits/stdc++.h`, 12 unaccounted structured-binding lookups in `<format>` refuse 2 units. They predate this round.

## The unit
- Head `65bad21e` on neon's branch `wp/122-reach-audit`, holding main `43cec8fc`. The coordinator gates it with main `96c95f0b` merged.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c`, detached at `65bad21e`. It is yours alone.
- The round: `git log --first-parent 811f0be5..65bad21e`, and the diff from `10390862` (FR3's main merge) to `65bad21e`.

## The questions
1. **MF2 closed as a class?** Re-run e12a–e12g, and every probe of re-check c, with Rule 13 off and on.
   - Is the site-9 condition sound? Can a site-9 entry written into an *enclosing* unit or `<order>` stand in for a lookup whose change the owner's digest misses? Build a pair where the site-9 entry is in an enclosing unit, the owner's meaning changes, and the owner stays `equal`.
   - For each of the 71 orphan classes, build one pair where the orphaned lookup's meaning changes, and show it is refused or digested: noexcept, a declarator qualifier, the `_BitInt` width, a placeholder constraint, an explicit-instantiation template-id, a destructor name and vector_size.
   - Is e12d's "reported but not refused" right? Say what reports it.
2. **MF3 and the per-inclusion keys.** Re-run m5 and m5b. Then try:
   - an extent spanning three files;
   - a header included twice in one TU, with an owner extent inside each inclusion;
   - an `#include` inside a macro argument;
   - a body in a `.inc` file included in the middle of a declarator;
   - a broken locator: is the whole TU refused, with a named cause?
3. **The three extra fixes.**
   - **Several entities in one declaration:**
     - `int a = f(), b = g();`
     - `struct S {} s1, *s2;`
     - `template<class T> T x = h<T>(), y = …;` (check whether it is valid)
     - structured bindings
     - a declaration from a macro
     - Does a node in the shared part refuse every tied entity, and only those?
     - Over-refusal: how many units does it refuse on the gate corpus and on `bits/stdc++.h`?
   - **Explicit instantiations:** an explicit instantiation declaration (`extern template`) before and after the definition; a member of a class template explicitly instantiated.
   - **The per-inclusion fold keys:** a fold expansion in a header included twice.
4. **The structured-binding note.** Find the cause of the 12 unaccounted lookups in `<format>`. Is it a Slip or a Kiln gap? Is any of them a wrong answer, a change that is neither digested nor refused?
5. **Mutants.**
   - Re-run re-check c's survivors and FR3's 34.
   - Confirm or refute the four claimed equivalent or unobservable ones.
   - For the five mutants killed only by the gate test, is that test deterministic and in the default `cargo test` run?
   - Add up to 8 of your own aimed at Q1–Q3, for example:
     - site-9 accepted from any unit;
     - per-inclusion keys collapsed to per-file for one map;
     - shared-part nodes going to the first entity only;
     - a broken locator ignored for one path.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest --lib reach::`, `--test reach`, `--test written_on_off`, `--test differ`, `--test equal`;
   - `slip_cli --lib worker`, `--test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test reach`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-122d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Check C++ probes with `clang++-19 -std=c++20 -fsyntax-only`, using `static_assert` or a run to prove a meaning change.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-122/d/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a pair and clang's proof of the meaning change;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check c's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-122/d/findings.md`.
