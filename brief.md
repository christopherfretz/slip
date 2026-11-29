# Targeted re-check of WP-122 fix round 2 (the reach audit, Rule 13, the reach net). TRUSTED BASE, a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-122 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-122 audits which expression nodes the digest reaches ("reach"), and the reach net makes any node the digest does not account for fail closed in the unit that owns it. `slip_digest` is trusted base: **a node whose change is not digested and not refused is a wrong `equal` / wrong `verified`.** An over-refusal is a should-fix.

## Background
- First review: `/Volumes/AgentWork/slip-helper/.build/review-122/findings.md` (probes `probes/`, `mut/`). Second review (of FR1): `/Volumes/AgentWork/slip-helper/.build/review-122/b/findings.md` (probes `b/probes/`, mutants `b/mut/`, `kiln2_repro.cpp`). Read the second fully. It found:
  - W1: a redeclared partial specialisation matched against its forward declaration's head (Kiln #2, `spec.rs:632-656`);
  - M1: with the net on and no `decl_extents`, every owner is `None` (over-refusal);
  - M2: A (`SemaResolvedLookup`) still open on the orphan paths (a3, a4, a6 give `net_causes=[]` with Rule 13 off);
  - M3: an Unaccounted node owned by a non-templated unit dropped silently, including when the locator skipped its exact owner;
  - S1: the deleted `:371` filter was not redundant (a digest change with the net off); S2: RB1, RB2, RB7, RB8, RB9 survive; S3: `SemaResolvedLookup`'s third disjunct fires with owner `None`.
- The coordinator's ruling on W1: no Slip workaround; pending pairs naming Kiln.
- Neon's FR2 handback (PR #24, head `b57a0f58`, current main `7bf430e5` merged; `docs/wp/WP-122.md`):
  - W1: `fk2_sem`, `fk2_args` as `# pending` (`# needs: kiln`) differ pairs, documented in `spec/digest-kinds.md` and `spec/landed/digest/WP-122.md`.
  - M1: the `slip_cli` worker forces `parse.written = true` whenever `reach_net` is on (`ensure_reach_net_written`); on libstdc++ tables-on 2/14,399 refused vs tables-off 13,053/13,287.
  - M2: an exact AST `ExprOwnerMap` replaces the tautological check on the orphan, wrapper and non-orphan paths; 0 over-refusal on 4,204 pair dirs.
  - M3/RB12: fail closed in any unit in `reach::apply_net`, and `LocateHit::Skipped` sentinels in `UnitLocator` for skipped non-friend `Derived` owners.
  - S1/RB10: restored `!templ::made_by_instantiation(w, x)` in `own_spelling::redecl_spellings`; new pair `spelling-redecl-nested-class-tmpl`.
  - S2: RB1, RB2, RB7, RB8, RB9 killed. S3: `owner == None` → `UnitStatus::NoOwner`; explicit instantiations get their own written extent.
  - Its variant sweep (`30b608ba`, 14 tests) found and fixed two bugs: multi-decl macros collapsing onto one span in `UnitLocator` (now `UnitLocator::by_macro` keyed by `common_macro_span`), and `LocateHit::Skipped` missing `function_body_locs` (cross-file `#include "body.inc"` bodies re-routed). 13/13 mutants killed.

## The unit
- Head `b57a0f58`. The coordinator's full gate runs separately; do not run one.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c`, detached at `b57a0f58`. Yours alone.
- The round: `git log --oneline --no-merges origin/main..b57a0f58` and the diffs of `0598ea2a` and `30b608ba`.

## The questions
1. **M2 closed as a class.** Re-run the second review's a1–a6 with Rule 13 off and on. Then attack the `ExprOwnerMap`: an expression in a default argument, a default member initialiser, a template default argument, a `requires` clause, a `noexcept` operand, a lambda in a default argument, a structured-binding initialiser, an `#include`d body, a macro-written function with two bodies, and the same expression node reachable from two owners (a pattern shared by instantiations). Is every node mapped to exactly the owner that digests it, and is an unmapped node refused, never dropped?
2. **M3 closed.** Re-run the M3 probes. A skipped `Derived` owner: is each node it holds refused in the unit that a refactor of it would change? Try the cross-file body and macro cases beyond neon's tests: a body split across a macro and an include; a skipped owner nested in another skipped owner; a friend `Derived`.
3. **M1 and production.** `ensure_reach_net_written` forces `parse.written = true` when the net is on. Is the net on in production verify jobs today? If so, does forcing `written` change any digest byte (with the net off, digest-byte equality must hold: re-run the `--test reach` on/off byte check over all sides). Is the memory cost of `written` measured (it was +RSS on the corpus before)?
4. **S1.** With the net off, re-run the second review's S1 probe: the digest must be byte-identical to main's. Does `spelling-redecl-nested-class-tmpl` fail on the S1 mutant?
5. **The two sweep bugs.** `UnitLocator::by_macro` keyed by `common_macro_span`: can two different decls share a `common_macro_span` and still be routed wrongly (a macro that expands to two functions plus a third from a nested macro; the same macro invoked twice on one line)? `function_body_locs` for skipped owners: same question for a body that is itself a macro argument.
6. **W1 pending pairs.** Do `fk2_sem` and `fk2_args` reproduce the Kiln defect (read their expect lines)? Is the docs text accurate about what stays wrong until Kiln fixes it, and does any production path rely on it?
7. **Mutants.** Re-run the second review's survivors, at least 4 of FR2's 13, and up to 8 of your own aimed at questions 1, 2 and 5.
8. **Regressions.** `cargo test -p slip_digest --test reach --test written_on_off --test differ --test equal`, `-p slip_digest --lib reach::tests`, `-p slip_cli --lib worker`, `-p slip_cli --test pitfalls`.

## Method
- Narrow tests only, e.g. `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test reach`.
- Check C++ probes with `clang++-19 -std=c++20 -fsyntax-only`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them under `/Volumes/AgentWork/slip-helper/.build/review-122/c/`, then delete the originals by explicit path.
- Apply mutants one at a time; revert each with `git checkout -- <file>`.
- For a digest-byte comparison against main, use a private `SLIP_TEST_ROOT` under `/build/slip-helper/` and remove it after.
- `git status --short` must be empty at the end, apart from `kiln`.

## Host rules
- Source env.sh in the same command as cargo.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern.
- No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.

## Final message
Findings ranked: wrong-answer; must-fix; should-fix (over-refusal); note. Each with file:line, a probe with clang's answer, and a fix. Include the status of each second-review item (closed/open), the mutation table, and any Kiln findings with self-contained reproductions. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-122/c/findings.md`; if writing it is refused, put the whole text in your final message.
