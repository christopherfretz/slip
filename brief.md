# Targeted re-check of WP-180 fix round 2 (guard-skipped inclusions in the ownership walk). TRUSTED BASE, a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-180 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-180 closes guard-skipped inclusions in the ownership walk (`crates/slip_digest/src/owned.rs`, `crates/slip_kiln/src/inclusions.rs`). Ownership decides which files a migration may change. **A file or entity wrongly taken as owned (`made` where the dependency was compiled against the old name), or a verdict that should be indeterminate and is determinate, is a wrong answer.** Over-refusal is acceptable but counted.

## Background
- First review: `/Volumes/AgentWork/slip-helper/.build/review-180/findings.md`. Re-check 1 (of FR1): `/Volumes/AgentWork/slip-helper/.build/review-180/b/findings.md`, probes `b/probes/` (`rules-owned/zz_*` fixture dirs for `crates/slip_digest/tests/rules/owned/`, `zz_review180.rs`, `zz_cross_tu.ownership_observers.patch`), mutant switch `b/mut/switch.py`. Read it fully. It found WA1 (external Lakos guard in a read-only file hides the inclusion), WA2 (dispatch header with no declarations escapes the check through the body-not-read heuristic), WA3 (body skipped by a guard defined elsewhere, with a non-MI tail), MF1 (the heuristic `owned.rs:1144-1170` untested and over-refusing), MF2 (header-unit `import` regression), SF1/SF2, notes.
- The coordinator's FR2 rulings: a skipped group on a read-only chain whose condition reads an owned file's macro definition → indeterminate (`ownership/skipped-group-reads-owned-macro`); n9; drop the heuristic (MF1); import `Entered` rows seed like `Imported`; SF1/SF2/N1; the `-D` limit named.
- Neon's FR2 handback (PR #30, head `5abddbe7`, main `7bf430e5` merged; `docs/wp/WP-180.md`, `spec/landed/verify/WP-180.md`):
  - WA1–WA3 + n9: per-skipped-group defining `FileId`s in `slip_kiln::inclusions`, the new cause, localised with the opener's `file:line` in `slip_cli::locate`; W1 excludes only `skipped_by_own_macro` instances.
  - MF1: heuristic dropped (`q13`, `q13b` now `made`, determinate). MF2: `is_header_import` `Entered` rows seeded like `Imported`; `IncContext::Imported` skipped conditionals recorded.
  - SF1/SF2/N1: adopted `E3`, `q02b`, `q15`; `s17_cross_tu_skip_tainted_stage3`; spec updated.
  - Its variant sweep (`bff32245`) found and fixed 3 bugs: (1) an owned `#undef` / `#pragma pop_macro` of a read-only / `-D` / predefined macro was ignored (`SkippedUndefRead`, `Walk::cond_reads_owned_macro`); (2) `reads_earlier_self` exempted a whole compound condition that also read a foreign owned macro (now exempts only `row.file`); (3) a skipped conditional imported from a skip-tainted file was missed (`import_site_is_ro`). 13/13 mutants killed.

## The unit
- Head `5abddbe7`. The coordinator's full gate runs separately; do not run one.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180c`, detached at `5abddbe7`. Yours alone.
- The round: `git log --oneline --no-merges origin/main..5abddbe7`, the diffs of `11da40f9` and `bff32245`.

## The questions
1. **WA1–WA3 closed as a class.** Re-run every `zz_` fixture of re-check 1 and `zz_review180.rs` (incl. D, E1–E3) and the cross-TU patch. For each, state the verdict now and whether it is right. Then attack the new rule ("a skipped group whose condition reads an owned file's macro definition"):
   - a condition reading a macro defined by an owned file **through another macro** (`#define WANT defined(Y_H)` is not valid in `#if`, but `#define Y_GUARD Y_H` then `#ifndef Y_GUARD`… check what is valid with clang);
   - `__has_include("y.h")` in the condition; `#ifdef` of a macro defined by an owned file that is itself reached only through a read-only file;
   - a macro defined in an owned file and redefined (same value / different value) in a read-only file before the condition;
   - a guard macro defined on the command line (`-D Y_H`) — the named `-D` limit: quote it and check the code matches;
   - a skipped `#elif` / `#else` arm whose condition reads an owned macro; nested skipped groups; a skipped group inside an imported header unit;
   - the same header read-only in one TU and owned in another (cross-TU, both orders).
2. **The three sweep fixes.** For each, try a neighbour: `#undef` then re-`#define` in owned code; `push_macro`/`pop_macro` nesting; `#undef` inside a skipped group; a compound condition with three files' macros; an import inside a skipped group of a tainted file; an import of a header unit that includes an owned header.
3. **MF1/MF2.** With the heuristic dropped, re-run `zz_q13`, `zz_q13b` and the LLVM-style `.def` shapes: correct `made` and determinate? MF2: D is `fixed M` again? Is `UnitInfo/imports` still marking every importing unit indeterminate (so D is safe either way), and is that stated?
4. **Over-refusal count.** Count over-refusals on re-check 1's fixture set and on `crates/slip_digest/tests/rules/owned/` against main `7bf430e5`. Which existing fixtures changed verdict, and is each (a) a correct refusal, (b) an over-refusal, (c) a wrong answer?
5. **Cost.** The new per-group defining-`FileId` tracking in `slip_kiln::inclusions`: is it bounded (per group, not per token)? Estimate on a header with thousands of conditional groups (write a generated probe; debug build, compare with main).
6. **Spec.** Quote `spec/verify.md`'s rule as changed (§2.1, §9.2) and check the code against it, including that §9.2 no longer overclaims.
7. **Mutants.** Re-run re-check 1's survivors, at least 4 of FR2's 13, and up to 8 of your own aimed at questions 1 and 2.
8. **Regressions.** `cargo test -p slip_digest --test rules`, `-p slip_kiln --lib`, `-p slip_kiln --test snippet`, `-p slip_cli --test rebuilt --test ownership_observers --test pitfalls`.

## Method
- Narrow tests only, e.g. `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test rules`.
- Check C++ probes with `clang++-19 -std=c++20 -fsyntax-only`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them under `/Volumes/AgentWork/slip-helper/.build/review-180/c/`, then delete the originals by explicit path.
- Apply mutants one at a time; revert each with `git checkout -- <file>`.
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
Findings ranked: wrong-answer; must-fix; should-fix; note. Each with file:line, a probe and a fix. Include the status of each re-check-1 item (closed/open), counts of over-refusals and missing refusals, the mutation table, and any Kiln findings with self-contained reproductions. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-180/c/findings.md`; if writing it is refused, put the whole text in your final message.
