# Re-check of WP-122 fix round 4 (the Kiln K1 tripwire, per-node bless, locator-broken; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 4 of WP-122 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-122 audits which expression nodes the digest reaches ("reach"). The reach net then makes any node the digest does not account for fail closed in the unit that owns it. `slip_digest` is trusted base. **A node whose change is neither digested nor refused is a wrong `equal` or a wrong `verified`.** An over-refusal is a should-fix.

Fix round 4 was done by an Opus implementer here. Treat its claims as claims. This is a **targeted** re-check: re-check d (`.build/review-122/d/findings.md`) cleared FR3, and the gate with main merged then failed on 2 unaccounted nodes. These are an unqualified friend class template head, for which Kiln keeps no row at our pin; Kiln fixed this in `41741ec90` (K-F3). FR4 answers that failure and d's should-fixes.

## Read
1. `.build/review-122/d/findings.md` (its SF1–SF5, N2, N3 and its probes `n1`, `n4`), and `.build/review-122/d/` for its probes.
2. The FR4 brief, `.build/impl-122-fr4/brief.md`; its scratch in `.build/impl-122-fr4/` (`variants_g.sh`, `variants_g.txt`, `mut/results.txt`).
3. `docs/wp/WP-122.md`, "Fix round 4"; `spec/landed/digest/WP-122.md` §4, §5, §10, §11; `spec/digest.md` §13.

## The implementer's claims
- **G:** `tests/reach.rs` has `KILN_K1_TRIPWIRE` (exactly 2 nodes: `wp126-sweep-constraint-requires-expr (A)` at `main.cpp:17:49` and `18:39`, both `BinaryOperator`, unit `O::S::<friend O::In>`) and `KILN_K1_REFUSED` (the one unit refused for them). `check_tripwire` fails if any other node appears or either vanishes. No classification rule and no blanket refusal.
- **SF1:** `fr4_sf1_pieces_above_the_common_inclusion` (probe n1) kills MF3-no-inner-pieces; the FR3 claim that it was unobservable was corrected.
- **SF2:** `fr4_sf2_macro_rows_without_a_covering_row_are_passed` (n4) kills Y8.
- **SF3:** a per-node blessed list `tests/reach/nodes.txt` (2,754 lines) and a moved-node print; named tests kill O2, MF2-nosite9, MF2-site9-anyunit and Y1 without the table.
- **SF5:** a new cause `reach/locator-broken` and the counter `digest.reach.locator_broken` replace `spelling/unreached` when the locator is broken.
- **N2:** `locate_rows` and `include_chain` share `MAX_INCLUDE_DEPTH = 64` (the outward search was 8).
- **N3:** the `qualified_lo` site-9 record is dropped; `site9_reached` records only `name_lo`. "No node kind needs the qualified location."
- **Main merge:** one semantic conflict, `reach_net: false` added to an `Options` literal in `tests/rules.rs`.
- **Mutants:** 47 in all, 41 killed by non-zz tests; RB8, F-S3a, F-skipbody, Y5 and Y6 accepted; Y4 is not applicable after N3. O4, P2 and Y2 are killed by the gate only.
- **Gate:** 4,384 dirs, 2 unaccounted (the tripwire), 0 unowned, 0 TU-wide, 1 refusal. The table was re-blessed against main's new pairs.

## The unit
- Head `4c5ebad5a`, pushed to neon's branch `wp/122-reach-audit`, holding main `d3740ce0b`. The coordinator is running the full gate on it.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122e`, detached at `4c5ebad5a`. It is yours alone.
- The round: `git log --first-parent 65bad21ea..4c5ebad5a`. Review the diff from `fb903be7d` (the merge fix-up) to `4c5ebad5a`, and the merge fix-up itself.

## The questions
1. **The tripwire (G).**
   - Is it exact? Can a *different* unaccounted node at the same location, or of the same kind in the same unit, hide behind it? Does it match by node identity or by location?
   - Is the refused unit the right one, and is the over-refusal only that unit?
   - Does the tripwire's presence anywhere in non-test code change what the production net does? It must be test-only.
   - Is the "remove the tripwire when it vanishes" message what a pin move to Kiln `41741ec90` will hit?
2. **N3, the dropped `qualified_lo`.** This is the claim most likely to be wrong. Build pairs where a site-9 lookup is written qualified (`A::B::f`, `::f`, `typename T::template X<…>`, a qualified destructor name, a qualified conversion operator, a qualified friend, a using-declaration) and its meaning changes. Each must be digested or refused, with Rule 13 off and on.
3. **N2 and SF5.**
   - An include chain of depth 64, 65 and beyond: what happens past the bound? Is it refused with a named cause, never a silent pass?
   - A broken locator under every path that can break it: is every unit of the TU refused under `reach/locator-broken`, and is the counter right?
4. **SF1, SF2, SF3.**
   - Do the named tests kill their mutants for the right reason, and not by accident?
   - `nodes.txt`: is the bless deterministic (run the gate test twice, and under a different `RUST_TEST_THREADS`)? Does it hide anything (an unaccounted node blessed as accounted)? Read the 2 unaccounted lines and a sample of 30 others.
   - Can the counts that moved in main's merge (`sema_resolved_lookup` 2,171→2,251, `sema_resolved_member` 178→180, `unit_already_indeterminate` 213→197) be explained by main's new pairs? Check at least the 16 fewer `unit_already_indeterminate`: which units, and why.
5. **Mutants.** Re-run the survivors and the three gate-only kills. Add up to 6 of your own aimed at Q1–Q3: for example the tripwire matched by unit only; `name_lo` recorded only for unqualified names; the depth bound silently passing; locator-broken counted but not refused. Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest --lib`, `--test reach`, `--test written_on_off`, `--test differ`, `--test equal`, `--test rules`;
   - `slip_cli --lib`, `--test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122e && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test reach`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-122e`, and remove it at the end by its fully written path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Check C++ probes with `clang++-19 -std=c++20 -fsyntax-only`, using `static_assert` or a run to prove a meaning change.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-122/e/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths (write every path out in full).
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a pair and clang's proof of the meaning change;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check d's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-122/e/findings.md`.
