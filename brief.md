# Targeted re-check of WP-174 fix round 2 (insertions; decision 7 is TB), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-174 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-174 adds insertions to edit sets (reduce, apply, verify obligations). Decision 7 is the trusted base: every spelled piece an insertion writes gets exactly one obligation with its exact post-image range, and no accepted insertion is lost.

Read the FR1 re-check first: `/Volumes/AgentWork/slip-helper/.build/review-174/b/findings.md` (probes `zzb_*` in `.build/review-174/b/zz_review174b_apply.rs`, mutants `mut2.py`, `run-muts.sh`). It found MF1 (dependent landings ignore insertions; RULED: fail closed, an error when a set has any insertion and any `Dependent` piece, including pieces inside insertions), SF1 (own-line after backslash-newline), SF2 (copy path indents differently from root), SF3 (B3/B7/B8 survivors).

## The unit
- PR #26, head `4916310e` (holds main `96ffa2ad`). Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174b`, detached at `4916310e`, yours alone. The coordinator gates the full ci separately.
- The fix round: `git log --oneline 587c93c6..4916310e` and `git diff 587c93c6 4916310e -- crates spec docs` minus main's changes (fix commits `6a551ab7`, sweep `74351def`).
- Neon's claims:
  - MF1: `LayoutError::DependentWithInsertions`; `landings::has_dependent` scans `set.edits` and `set.insertions.edits`; fail closed across `layout`/`landings`/`dependent_landings`, `slip_apply`, `slip_reduce::declared`; `spec/edits.md` §6.2, §7.1 and `spec/landed/edits/WP-154.md` §5.2 amended.
  - SF1: a preceding `\`-newline (LF and CRLF) is treated as code in `emit_insertions` and `Expansion::append`.
  - SF2: `Expansion::leading_insert` records `(eol, split)`, so `append` moves leading `[ \t]*` past leading insertion batches like the root.
  - SF3: your `zzb_inner_copy_conjuncts` adopted; a `;` copy-path check; a stronger property generator.
  - Sweep found and fixed 2 bugs in `compose.rs`: consecutive leading insertions in a copy with zero code bytes between them did not advance `split`; back-to-back insertions in one batch where `batch[0]` ends with `\` joined `batch[1]` to the spliced line.
  - 11/11 mutants killed (7 FR2 + 4 sweep).

## The questions
1. **MF1 closed (TB)?** Re-run your three `zzb_dependent_*` probes: each must now be an error, in debug and in the release-path logic (no panic, no wrong tokens). Is the fail-closed check reached on EVERY path that computes landings or `Declared.tokens` (grep for callers of `collect_landings`, `dependent_landings`, `layout`)? Is a `Dependent` piece nested inside an insertion's pieces (any depth) seen? Does `slip check` report the error rather than refuse silently or accept? Are the spec amendments accurate to the code?
2. **Decision 7 after SF1/SF2 and the two sweep fixes.** The fixes move whitespace and EOLs, so obligation ranges shift. Probe: a splice before an insertion on the copy path and at the root; consecutive leading insertions in a copy, depth 1 and 2; CRLF; tabs; an insertion at byte 0 and at EOF; a batch of 3 where the middle one ends in `\`. Each spelled piece: exactly one obligation, exact range. Each result: does it parse as intended (`clang++-19 -std=c++20 -fsyntax-only` where you can produce the text)?
3. **Root vs copy agreement.** For SF2's shapes, is the copy path's text now byte-identical to the root path's? Write a few differential cases of your own beyond neon's.
4. **SF3 and mutants.** Re-run B3, B7, B8 and N2, at least 4 of neon's 11, and up to 6 of your own aimed at questions 1 and 2.
5. **Regressions.** `cargo test -p slip_model`, `-p slip_apply`, `-p slip_reduce`, and the slip_cli targets the diff touches.

## Method
- Narrow tests only: `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p <crate> [--test <target>]`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them under `/Volumes/AgentWork/slip-helper/.build/review-174/c/` and delete the originals by explicit path.
- Apply mutants one at a time; revert each with `git checkout -- <file>`.
- `git status --short` must be empty at the end, apart from `kiln`.
- Any test needing a work directory: a private `SLIP_TEST_ROOT` under `/build/slip-helper/` (remove it after).

## Host rules
- Source env.sh in the same command as cargo. No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.

## Final message
Findings ranked: wrong-answer (a lost insertion, a missing or wrong obligation, a dependent landing computed wrong instead of refused); must-fix; should-fix; note. Each with file:line, a reproduction and a fix. Include each FR1-re-check item's status (closed/open) and the mutation table. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-174/c/findings.md`; if writing is refused, put the whole text in your final message.
