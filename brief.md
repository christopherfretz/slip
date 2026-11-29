# Re-check of WP-174 fix round 6 (insertion claims, decision 7; TRUSTED BASE): a targeted re-check

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-174 adds insertion claims to edit sets (EDTS v3 §2, SHRD section 38). Decision 7 says an insertion lands byte for byte the same whether its anchor is reached through the root spelling or through a copy.
- Code: `crates/slip_apply/src/{build,compose}.rs`.
- Spec: `spec/edits.md` §4.2 and §7.1, and `spec/landed/edits/WP-174.md`.

WP-174 is M4-F1, on the namespace migration's critical path. **A wrong answer** is any of these:
- an applied edit whose text clang reads differently from what the claim says;
- an insertion lost;
- root and copy that differ in tokens or order;
- a shape §7.1 says is refused or identical that is not.

## Read
- `docs/wp/WP-174.md`: "Fix round 6".
- **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-174/f/findings.md`:
  - WA-1: the `>` split exemption fired on a `>>` the edit formed;
  - SF-1: H2, H4 and H6 survived;
  - SF-2: the over-refusals;
  - N-1.

  Its probes, differential and mutant scripts are in `.build/review-174/f/`.
- The round's scratch: `.build/impl-174-fr6/`.

## The unit
- Head `1fba8dac`, on `wp/174-fr3`. The round is `9845cc95..1fba8dac`.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d`, detached at `1fba8dac`. It is yours alone.
- The coordinator gates it separately.

## The implementer's claims
- **WA-1.** Each expansion records where its bytes came from: a piece id per `text()` call plus the source offset, or none for literals, spelled text and indentation. `kiln_split` now needs every byte of the punctuator to come from one piece, at consecutive offsets (`one_text`). There are 40 formed-punctuator refusals. A deletion that joins `> X >` with the run at the join is also refused.
- **SF-1.** H2, H4 and H6 are killed by `fr6_trigraphs_off_reading_tab_gaps_and_measured_edits`.
- **SF-2.**
  - `directive_end` stopped only at `\n`; it now stops at `\r\n` too. The same bug caused all 9 differential root refusals.
  - Producers bind an `after` insertion that follows a directive at the next line start (§4.2, 09 §5.4).
- **N-1.** §7.1 now says "up to indentation and line endings".
- **A named exception the implementer raised: an identity copy whose edge is exactly at a real Kiln `>>` split is now refused** where the root builds. This is in §7.1 as a named exception. The looser rule it proposes (same file and consecutive source offsets, any piece) would also accept two adjacent copies of the source's own `>>`.

## The questions
1. **Is WA-1 closed as a class?** The class: an allowance for a cut that Kiln makes, applied to a token the edit formed. Re-run re-check f's probes and differential. Then try to form a punctuator across pieces in ways the 40 do not cover:
   - through indentation bytes;
   - through a copy of a copy, where the inner copy's piece id differs and its offsets are consecutive;
   - through a splice inside the punctuator (`>\⏎>`), and through trigraph forms;
   - through `<:`/`%>` digraphs and `<=>`;
   - with an identity copy and an edit inside it.
2. **The named exception.**
   - How can a real producer reach an identity copy whose edge lies exactly at a Kiln `>>` split? Think of the macro and include copies apply makes, and of a reducer's piece boundaries. If no producer can make it, say so.
   - Is the strict rule right, or the looser one? Show whether "two adjacent copies of the source's own `>>`" gives a wrong answer under the looser rule, or the same bytes as the root.
3. **The CRLF fix.** Check every line-end reading in `compose.rs` and `build.rs` for lone `\r` and for `\r\n` at end of file. Did the fix change any accepted LF image?
4. **Mutants.** Re-run G1–G14, H1–H6 and the round's I1–I4. Add up to 4 of your own aimed at Q1. Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
5. **Regressions.** Run:
   - `slip_apply`: `--lib` and `--test insertions`;
   - `slip_model`: `--lib` and `--test insertions`;
   - `slip_reduce --test insertions`;
   - `slip_cli --test insertions`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_apply --test insertions`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-174g`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Compare with `clang++-19 -std=c++20 -E` and `-fsyntax-only`, and with `-std=c++14 -trigraphs` for trigraphs.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-174/g/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths (including `$W/…`).
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes;
- the status of each of re-check f's items;
- answers to Q1–Q5;
- the differential counts;
- the mutation table.
