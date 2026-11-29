# Re-check of WP-174 fix round 3 (insertion claims, decision 7; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-174 adds insertion claims to edit sets (EDTS v3 §2, SHRD section 38). Decision 7 says an insertion lands byte-for-byte the same whether its anchor is reached through the root spelling or through a copy (a macro or `#include` copy). Code: `crates/slip_apply/src/{build,compose}.rs`, `crates/slip_model/src/{edits,landings}.rs`, `crates/slip_reduce`. Spec: `spec/edits.md` §4.7, §6.2, §7.1.

**A wrong answer** is any of these:
- an applied edit whose text clang reads differently from what the claim says;
- an insertion lost;
- an obligation missing or with the wrong range;
- root and copy that differ in tokens or order;
- a shape §7.1 says is refused or identical that is not.

WP-174 merged at FR2. Fix round 3 was done by an Opus implementer here. Its central change is a **single `settle` pass** over each file's whole post-image, which now decides line structure. Before, `emit_insertions` and `Expansion::append` each decided it, and they disagreed.

## Read
- `docs/wp/WP-174.md`: the "Merge (coordinator, 2026-11-29)" items, and "### Fix round 3 (Opus implementer, 2026-11-29)" with its variants and mutation table.
- The FR2 re-check this round answers: `/Volumes/AgentWork/slip-helper/.build/review-174/c/findings.md`. Its probes are `zz_review174c_apply.rs` and `zz_review174c_cli.rs`, its clang ground truth is `clang-out/`, and its mutants are `mut3.py`.
- `spec/edits.md` §6.2 and §7.1 as amended.

## The unit
- Commit `620aca8b` on `wp/174-fr3`, off main `43cec8fc`. Its full gate with main merged (`962b6435`) is green.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d`, detached at `620aca8b`. It is yours alone.
- Review the round with `git diff 43cec8fc 620aca8b`.

## The questions
1. **`settle` as a design (TB).** Is it the only place that decides line structure now? Grep for line-ending or whitespace writes left in `emit_insertions`, `Expansion::append` and `compose.rs`.
   - Are the marks (`Open`/`Item`/`End`/`Close`) carried exactly through every copy depth?
   - Can a mark be lost, duplicated or misordered when copies nest, overlap, or are clamped?
   - Does the signed landing shift keep every obligation range exact? Check each spelled piece: exactly one obligation, with its exact post-image range.
2. **Root vs copy.**
   - Write your own differential of root against copy beyond the implementer's: macro arguments, nested `#include`, depth 3, CRLF and lone `\r`, `\f`/`\v`, two batches at one offset, `before`/`after` at one offset, an insertion at byte 0 and at EOF, and an insertion whose own bytes contain a splice.
   - Byte-compare, and check each image with `clang++-19 -std=c++20 -fsyntax-only` (or `-E` for directives).
   - The one shape §7.1 names as different (an offset outside the copied range with non-`[ \t]` bytes before the range's end): is it really only line breaks and whitespace, never tokens or order?
   - Can a line comment or a `#` directive in those bytes change what clang reads, for example by putting an insertion inside a `//` comment, or by making it start a directive line?
3. **`splice_open` and `close_splices`.**
   - Is "at most twice" enough for every input, given that an insertion can itself end in several splices?
   - Is reading both trigraph modes correct for apply, so that a directive found under either reading refuses?
   - Look for a byte string where clang with trigraphs off joins lines that `splice_open` says are not joined, or the reverse.
4. **The visible root change.** `x = g; foo;` with a run before ` foo` now gives `x =\ng;\n foo;`, and six expectations changed.
   - Is that text clang-equivalent in every case? Watch for a line break inside a raw string, a `#` at line start, `//` comments, and `\` at end of line.
   - Is the change confined to whitespace?
5. **N-3 and N-4.** Do `Layout::landings()` and `for_each_spelled()` refuse on every caller path? Does `slip check` still report MF1's refusal with the documented exit status?
6. **Mutants.**
   - Re-run `mut3.py` and the implementer's mutants.
   - Add up to 8 of your own, aimed at Q1–Q3: settle skipped on the copy path, mark dropped at depth 2, shift sign wrong, `close_splices` once, trigraph reading off.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.**
   - `slip_apply --lib` and `--test insertions`;
   - `slip_model --lib` and `--test insertions`;
   - `slip_reduce --test insertions`;
   - `slip_cli --test insertions`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_apply --test insertions`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-174d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-174/d/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- `git status --short` must be empty at the end.

## Final message
Your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes;
- the status of each FR2 re-check item;
- answers to Q1–Q7;
- the mutation table;
- Kiln findings, each with a reproduction.
