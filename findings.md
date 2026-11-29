I don't recommend merging this as trusted base yet. Fix round 3 closes most of what the FR2 re-check left open, but one class it meant to close is still open: a copy can still reorder insertions. In that shape §7.1 promises the copy is byte-identical to the root, and clang reads the result differently. No current producer emits that shape and verify would catch it, but under this brief's definition it is a wrong answer.

## Wrong answers

**WA-1. Crossed sides across a copy edge reorder insertions (the SF-D class, still open).**
- **Shape:** an `after` insertion whose offset is later than a `before` insertion's offset, in the same white-space gap between two tokens. A copy edge between them, or a clamp across one of them, swaps the two.
- **Why:** the SF-D fix orders insertions only within one copy. A run placed at a copy's edge is written before or after the root's run, or a neighbouring copy's run, in emission order, not in `(at, side, rank)` order.
- **Repro:** pre-image `int x = 1; int y = 2;\n`, with two insertions:
  - `before` at 10, bound to `int` at 11..14: `#define G 1`
  - `after` at 11, bound to `;` at 9..10: `int g = G;`
- **Results:**
  - Root: `int x = 1;\n#define G 1\nint g = G;\n int y = 2;\n`. clang accepts it.
  - The swapped image, `int x = 1;\nint g = G;\n#define G 1\n int y = 2;\n`, comes out with each of these copies: `[0,10)`, `[11,21)`, the split at 10, and the split at 11.
  - `clang++-19 -std=c++20 -fsyntax-only` rejects it: `use of undeclared identifier 'G'`.
- The bytes between offset and copy edge are one space, so §7.1 says identical. Files are in `clang-out/cross/`.
- **Scale in my differential:** 31 images in 15 of 2,992 cases have a different clang token stream. Every one is a reordering (same token multiset). 19 of them are in shapes §7.1 calls identical; 12 are in its named exception, which promises "never in tokens or order".
- **Fix:** either order runs that meet with no byte between by their original `(at, side, rank)`, or refuse crossed sides in layout. In both cases, add the repro above as a test.

**WA-2. A copy edge inside a comment (format-only).** The script API cannot make this, because ranges are token extents. But §7.1 says the exception shape never differs in tokens.
- **Line comment:** `int a; // note x\nint b;\n`, `after` at 16 bound to `;`, copy `[0,10)`. The copy gives `int a; //\nint g = 1;\n note x\n…`. clang: `unknown type name 'note'`.
- **Block comment, copy end:** `int a; /* note */\nint b;\n`, `after` at 17, copy `[0,10)`. The insertion lands inside the comment; `clang -E` shows it gone (insertion lost).
- **Block comment, copy start:** `int a; /* note */ int b;\n`, `before` at 6, copy `[12,24)`. Same result: the insertion is lost.

**WA-3. Tokens between an offset and its bound token.**
- **Repro:** `int a = x + y;\n`, `before` at 8 bound to `y`, copy `[12,13)`.
- **Result:** root reads `= 0 + x + y`; the copy reads `= x + 0 + y`.
- **Why:** §4.2 only requires `at <= token.lo`, and §7.1's exception lists "other bytes" as allowed in that gap.

For WA-2 and WA-3, either refuse when the clamp crosses a token or lands in a comment or literal (`scan_directives` already lexes), or narrow §7.1's claim.

## Must-fix
- **MF-1:** WA-1.
- **MF-2:** §7.1's exception sentence is false as written (WA-1 through WA-3, and SF-2 below). Fix the code or narrow the claim.

## Should-fix
- **SF-1. A `??=` directive is not refused.** Under trigraphs, clang and Kiln (`trigraph_char`: `=` is `#`) read `??=` as `#`; `scan_directives` does not.
  - **Repro:** `??=define G 1\nint b = G;\n`, `before` at 12 bound to `1`, text `+ 0`.
  - Apply accepts it and writes `??=define G\n+ 0\n 1…`. Under `clang++-19 -std=c++14 -E` this gives `int b = ;`. The same shape with `#` is refused.
- **SF-2. White-space-only differences in a shape §7.1 calls identical.** This happens when the offset sits inside trailing `[ \t]` and the copy edge is after it.
  - **Repro:** `int a;  \nint b;\n`, `before` at 7 bound to `int b`.
  - Root: `int a;\nint g = 1;\n  \nint b;\n`. Copy `[8,15)`: `int a;\nint g = 1;  \nint b;\n`.
  - 34 such images; tokens are the same.
- **SF-3. Mutant D5 survives.** It drops the trigraphs-off reading of the directive check. It is not equivalent: in `int a; // c ??/\n#define G 1\n…` the directive exists only with trigraphs off, and the mutant accepts an insertion inside it. Add `zzd_directive_found_only_with_trigraphs_off` (in my probe file) as a real test.
- **SF-4. B3 and B7 are killed only by tests named `zz` or `zzb`** (`zz_inner_copy_of_unrelated_edit_suppresses_travel`, `zzb_inner_copy_conjuncts`). They are tracked tests; rename them.

## Notes
- **N-1. Stale docs:** `landings.rs:89` and `spec/landed/edits/WP-174.md:91` still say carried insertions are sorted by `(at.clamp(..), side, rank)`.
- **N-2. Same for root and copy, and the same in FR2:** the text after a run starts a new line.
  - A bound `#` inside macro arguments becomes a directive. `#define IGN(...) 0` / `IGN(a # b)` gives `invalid preprocessing directive`.
  - An insertion inside a C++20 `import n;` line breaks it, and the scanner does not treat module or import lines as directives.
- **N-3. Memory:** `settle` holds a second copy of each post-image that has insertions, as the handback says.

## FR2 re-check items
| Item | Status |
|---|---|
| MF1 | Closed. Reviewer c's `zzc_slip_check_dependent_with_insertions` gives exit status 3 with the documented message. |
| SF-A | Closed: no joined line in about 66k images, including cuts between `\` and the line ending and between `\r` and `\n`. |
| SF-B | Closed for `\` and `??/` with spaces; `??=` is new (SF-1). |
| SF-C | Closed. |
| SF-D | Closed within one copy; open across a copy edge (WA-1). |
| SF-E | Open (MF-2). |
| N-1, N-2 | Closed as reported; one white-space variant remains (SF-2). |
| N-3 | Closed. `build` calls `for_each_spelled` only when there are no insertions. |
| N-4 | Closed. |
| N-5 | Documented. Two sweep mutants cannot be reconstructed. |

## Answers
1. **`settle` as the one place for line structure: yes.** Outside `settle` and `close_splices`, no line ending or white space is written. Marks are shifted exactly in `append` at every depth. Obligations were exact, one per spelled piece, in every image. Mutants D1, D2, D3 and D6 are killed. The gap is ordering when runs meet (WA-1).
2. **Root against copy:**
   - **Differential:** 2,992 generated cases (macro arguments, raw strings, comments, LF/CRLF/mixed/lone `\r`, `\f`/`\v`, spaced splices, splices inside insertions, insertions at byte 0 and EOF, `before` and `after` pairs at one offset) gave 66,190 built copy images. They were single, nested to depth 3, split, split inside an outer copy, two separate copies, and cross-file include copies at depth 1 and 2.
   - **Outcome:** 64,349 were byte-identical to the root, 1,788 differed in the exception shape and 53 differed outside it.
   - **The exception shape:** not only white space. It reorders (WA-1), and when cut in a comment or across tokens it changes tokens (WA-2, WA-3). A `#` directive in the gap is refused correctly.
3. **Splices:**
   - "At most twice" is enough: once one line ending is stripped, only a trailing `\`+white space can leave a splice open. The hand cases `\\\n\\`, `\\\r`, `??/\r\n??/` and `\\\n\\\r\n\\ ` are all closed, root and copy identical.
   - I found no byte string where clang joins lines that `splice_open` says are separate. The reverse, `??/` with trigraphs off, only adds a harmless line ending.
   - Reading both trigraph modes is right, but the trigraph reading misses `??=` (SF-1).
4. **Visible root change:** clang-equivalent. All 2,992 roots match a naive "blank line, text, blank line" reference token for token, under `-std=c++20` and `-std=c++14` (trigraphs on). Raw string, `//` and end-of-line `\` hand cases are fine. The six changed expectations are white space only; the seventh, `insert_rank_order`, is the intended SF-D ruling.
5. **N-3 and N-4:** both methods return `Err` on every caller path. `slip check` exits 3 with the documented message.
6. **Mutants:**
   - **mut3:** B3 and B7 are killed only by `zz` tests (SF-4); N2, MF1a and MF1b are killed; the other 9 fail to apply, because their code was removed.
   - **mut4 (27 mutants):** all reproduce as in the handback. C2 survives and I agree it is equivalent.
   - **Mine:** see the table below.
7. **Regressions:** all green.

| Target | Passed |
|---|---|
| `slip_apply --lib` | 6 |
| `slip_apply --test insertions` | 41 |
| `slip_model --lib` | 9 |
| `slip_model --test insertions` | 7 |
| `slip_reduce --test insertions` | 16 |
| `slip_cli --test insertions` | 4 |

## My mutants
| Mutant | Killed by |
|---|---|
| D1 `append` drops marks | many `adv_*` and `fr3_*` |
| D2 `append` keeps 4 marks | `fr3_copy_cut_mid_crlf_at_both_ends` and others |
| D3 shift made unsigned | `fr3_copy_keeps_root_order…` and others |
| D4 `close_splices` writes once | lib exhaustive test only |
| D5 directive check, trigraph reading only | **survives** (SF-3) |
| D6 landing boundary `>=` to `>` | many |
| D7 `\r` not a line end | `fr3_run_at_the_end_of_an_insertion…`, `fr3_runs_meeting_before…` |
| D8 `after_code` measured from the last landing | `fr3_spelled_white_space_before_a_run_stays` |

## Kiln findings
None. Kiln reads `??=` as `#` with trigraphs on, which is why SF-1 is a Slip finding.

## Housekeeping
- **Not a gap:** the first regression run failed only because the worktree's `kiln` submodule was not checked out. I checked it out at the pinned commit from the local object store, offline.
- **Clean state:** `git status --short` in the worktree is empty, every mutant is reverted, the original probe is deleted, and `/build/slip-helper/zz-174d` is removed.

Everything is in `/Volumes/AgentWork/slip-helper/.build/review-174/d/`:
- `zz_review174d_apply.rs` (the probe file; belongs in `crates/slip_apply/tests/`)
- `tokcmp.py`, `tokdiff.py`: the clang token comparisons
- `mut3d.py`, `mut4d.py`, `mut5.py` and `run-muts.sh`; results in `muts/muts.status`
- `logs/`: regression, differential and token-comparison logs
- `clang-out/`: the `cross/` and `hand/` images, the `diff/` cases, and `syntax.txt`