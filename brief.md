# Re-check of WP-174 fix round 5 (insertion claims, decision 7; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-174 adds insertion claims to edit sets (EDTS v3 §2, SHRD section 38). Decision 7 says an insertion lands byte for byte the same whether its anchor is reached through the root spelling or through a copy (a macro or `#include` copy).
- Code: `crates/slip_apply/src/{build,compose}.rs`, `crates/slip_model/src/{edits,landings}.rs`, `crates/slip_reduce`.
- Spec: `spec/edits.md` §4.2 and §7.1, and `spec/landed/edits/WP-174.md`.

**A wrong answer** is any of these:
- an applied edit whose text clang reads differently from what the claim says;
- an insertion lost;
- an obligation missing or with the wrong range;
- root and copy that differ in tokens or order;
- a shape §7.1 says is refused or identical that is not.

An over-refusal of a shape real refactorings produce is a should-fix. Say how common it is.

## Read
- `docs/wp/WP-174.md`: "Fix round 5", with its variants and mutation table.
- **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-174/e/findings.md`:
  - WA-1: the merge sort reorders insertions across anchors for out-of-order copies;
  - WA-2: a copy lands a run inside a post-image directive, comment or literal;
  - SF-1: punctuator edges;
  - SF-2: E3, E6 and E5;
  - SF-3: the raw string;
  - N-1 and N-2.

  Its supporting files are in `.build/review-174/e/`.
- The round's scratch, differentials and mutants: `.build/impl-174-fr5/`.

## The unit
- Head `9845cc95`, on `wp/174-fr3`. The round is `98552710..9845cc95`. Its commits are `4f355572`, `2ae032dd` and `9845cc95`; `793715c2` merges main.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d`, detached at `9845cc95`. It is yours alone.
- The coordinator gates it separately, with current main merged.

**Read this before anything else.** Partway through the round, the implementer lost its uncommitted implementation to a `git checkout -- compose.rs`. It rebuilt the code by replaying its recorded edit scripts on the base file. Its tests and differentials pass. Even so, read `compose.rs` and `build.rs` whole as they stand, not just the diff. Look for duplicated, half-applied or dead logic, and for a check that exists twice with different conditions.

## The implementer's claims
- **MF-1.** Insertions are sorted by claim only within one file's one source gap. Between gaps, the copies' order is kept. The two-file refusal is gone, because two files are always two gaps.
- **MF-2.** `check_contexts` lexes the post-image without its runs, under both trigraph readings. It refuses a run inside a directive (continuation lines included), a comment, a literal (raw strings included) or a token. It also refuses a run at the end of a token that holds an `after` insertion's bound token. It checks every run, which is stricter than the ruling.
- **SF-1.** Punctuators are read maximally, and identifiers include UCNs. Both ends of the bound token are checked. The one allowed cut is right after a leading `>`, which is Kiln's split.
- **SF-2** and **SF-3**: done. **N-1**: 1,992. **N-2**: pinned.
- **Two bugs found on the way:**
  - `quoted_end` did not read `??/` as an escape under trigraphs;
  - an `after` insertion's bound token was treated as unknown when another run or a copy lay between it and its run. The fix measures copies by the bytes they write.
- **Differentials:**
  - identity copies: 64,157 images, 0 problems, 0 token mismatches;
  - rearrangements: PROBLEMS5 is 0, against a new oracle, the root built on the rearranged file.
- Mutants: F7 and C2'' are argued equivalent. G1–G14 are all killed.
- **What it says is still open:**
  - `8 >> 1` cut after the first `>` is accepted, because the bytes are identical to a Kiln split;
  - an `after` insertion bound to a directive's last token at line end is now refused;
  - N-2 refuses two runs separated only by a splice;
  - edit-level gaps: edits that join a bound token to its neighbour, or cut a splice, a CRLF or a directive line, are accepted.

## The questions
1. **Are WA-1, WA-2 and SF-1 closed as classes?** Re-run re-check e's probes and differential (`tokcmp.py`, `tokdiff.py`, `mut*.py`), then go past them:
   - **MF-1:** more than one gap per file in the presence of copies of two files; a gap that is empty (two runs that touch); the order of insertions when one copy is of a file the root never includes directly; and insertions on both sides of a gap boundary. Is the rearrangement oracle a valid oracle, or can it agree with a wrong answer? Check a sample of its "same up to indentation and line-ending style" cases by hand: is that difference allowed by §7.1, and is it the same at root and copy?
   - **MF-2:** a run inside `#pragma`, `#error` and `#warning` text; a run inside a `_Pragma("…")` string; a run in a header name; a run at a directive line's end with a trailing comment; CRLF line ends; a run inside a `#if 0` group (is that a "directive"?); module and import lines (FR4's N-2 rule).
   - **SF-1:** the `8 >> 1` case. Can a claim reach apply with a bound token that is the first `>` of a real `>>` shift operator, from the script API or the reducer? If yes, the result is `8 > > 1`, which changes the meaning: a wrong answer. Show it, or show that it cannot reach apply. Do the same for `>>=` and `>=`.
2. **The rebuilt code.** Report what you found reading `compose.rs` and `build.rs` whole. Does every G mutant's pattern apply exactly once, as the implementer says? Are there checks in the code that no test reaches?
3. **The open edit-level gaps.** Edits that join a bound token to the text next to it, or cut a splice, a CRLF or a directive line, are accepted. Are these insertion defects in WP-174's scope, or edit defects that belong elsewhere? Give one reproduction of each, and say whether it is a wrong answer by the brief's definition.
4. **The over-refusals.** How common are an `after` bound to a directive's last token, and two runs separated by a splice, in the migration's planned edits (09 §15.3)? Read 09; no corpus run is needed.
5. **Mutants.**
   - Re-run E1–E6, F1–F19, C*, D*, T2'' and G1–G14.
   - Confirm F7 and C2'' are equivalent, or kill them.
   - Add up to 6 of your own aimed at Q1 and Q2. For example:
     - the gap test comparing files only;
     - the context lexer under one trigraph reading only;
     - the `>` split allowance widened to any `>`;
     - a copy measured by its source bytes, not the bytes it writes.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`, but only after any work of yours is saved elsewhere.
6. **Regressions.** Run:
   - `slip_apply`: `--lib` and `--test insertions`;
   - `slip_model`: `--lib` and `--test insertions`;
   - `slip_reduce --test insertions`;
   - `slip_cli --test insertions`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_apply --test insertions`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-174f`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Compare with `clang++-19 -std=c++20 -E` and `-fsyntax-only`, and with `-std=c++14 -trigraphs` for trigraphs.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-174/f/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes;
- the status of each of re-check e's items;
- answers to Q1–Q6;
- the differential counts;
- the mutation table;
- Kiln findings, each with a reproduction.
