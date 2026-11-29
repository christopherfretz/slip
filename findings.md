## Verdict: do not merge yet

FR5 closes everything re-check e raised. WA-1, WA-2, SF-1, SF-2, SF-3, N-1 and N-2 are all closed as classes. The differentials are clean, and the numbers match the handback exactly. Regressions are green.

Two things still block the merge, and both are narrow:

- **One new wrong answer (WA-1).** It is loud and no producer makes it today. The post-image context check's Kiln `>`-split exemption also fires when the edit itself forms the `>>`.
- **Three test gaps.** My mutants H2, H4 and H6 survive and none of them is equivalent.

The fix is one condition plus three tests. A re-check of only that would be enough.

## Wrong answers

### WA-1. A run lands inside a `>>` / `>=` that the edit formed from separate pieces
- **Input:** pre-image `bool c = 3 > 2;\nint v = 8 Q 1;\n`.
  - Replace `Q` with `[Literal(">"), Copy(gt, gt+1)]`, where `gt` is the `>` in `3 > 2`.
  - Insertion `before` at `gt`, bound token `(gt, gt+1)`, text `/*INS*/`.
- **Output (accepted):** `bool c = 3\n/*INS*/\n > 2;\nint v = 8 >\n/*INS*/\n> 1;\n`. The edit alone writes `8 >> 1`.
- **clang-19 -std=c++20:** `6:1: error: expected expression`.
- **Variant:** `[Copy(gt,gt+1), Literal("=")]` with an `after` insertion gives `8 >\n/*INS*/\n= 1` (same error).
- **Control:** the identifier analogue (`a` + copy of `b`, run at the join) is refused.
- **Cause:** `check_level` lets `kiln_split` excuse any cut after a leading `>` of a post-image punctuator.
  - In the post-image, apply can tell that this `>>` exists in no source text: its halves come from two different pieces.
  - Suggested fix: allow the split only when the punctuator's bytes on both sides of `p` were written from one contiguous source text. Refuse when a piece boundary is at `p`.
- **Severity:**
  - Every shape I built is loud. `> >` is a syntax error in an expression, and means the same as `>>` where it closes a template.
  - It needs a literal or copy ending in `>` right next to a copy that carries an insertion.
  - No producer makes it today.
  - It matches the brief's definition, and re-check e also counted loud cases (WA-2) as wrong answers.

## Must-fix
- None beyond WA-1.

## Should-fix
- **SF-1. Survivors H2, H4 and H6 are not equivalent.** Each one changes behaviour, and no non-`zz` test catches it.
  - **H2: context check under the trigraphs-on reading only.** The base refuses both shapes below; the mutant accepts them wrongly.
    - `int x = 1;\nint v = 1 ??' Q ' ;\n`, with `Q` replaced by a copy of `[0,10)` that carries a `before int` insertion. The mutant gives `… ??'\nint s = 0;\n int x = 1; ' ;`.
    - `…; ??/\n#define D Q\n`, same edit. The mutant gives `#define D\nint s = 0;\n int x = 1;`, which breaks the macro.
  - **H6: tab not part of a source gap.** `int v = t\t\t\tu;` with `before u` at 9 and `after t` at 12.
    - Root and every copy layout give `before_u, after_t`.
    - Under H6, `[cp(8,10), cp(10,13)]` (plain, with a literal between, or nested) gives `after_t, before_u`. Root and copy then differ.
    - The same happens with mixed blanks (` \t `).
  - **H4: an edit measured by its source bytes.** The mutant over-refuses where the base accepts:
    - `int a; /* a long comment here */ // d\nint b;\n` with the comment replaced by `/**/` (literal, or two copies), and `after ;` at the line end.
    - `int a = 1 ; /* … */` with the comment shrunk.
    - Editing a trailing comment between a `;` and an insertion at the line end is a plausible real shape.
- **SF-2. Over-refusal of `after` bound to a directive's last token (Q4).**
  - Shape: `namespace legacy {\n#include <cstddef>\n}` with the closing half bound to `>` and `at` at the token's end. It is refused ("inside a preprocessing directive"). With `at` at the next line start it is accepted.
  - Frequency: rare. Only M4's member-level `#include` that is wrapped as a unit hits it.
  - Remedy: either the spec / 09 §5.4 tells producers to use the next line start, or the rule is relaxed for non-`#define` directives.
  - Related: with CRLF, a `before` insertion at the end of a directive line is refused, while the LF form is accepted (`dle-crlf-before-at-eol`). Also rare.

## Notes
- **N-1. The rearranged-root oracle has limits.**
  - It shares the root implementation, so it agrees with WA-1 (`sf1-post-join-gg-oracle` comes out SAME).
  - Its clamped-position model disagrees with the spec's claim order when a copy edge splits one source gap and clamps the offsets apart.
    - Example: `int v = t   u;` with `[cp(8,10)," ",cp(11,13)]`. The code writes B,A, which is right per §7.1; the oracle writes A,B.
    - The generator never produces this shape (PROBLEMS5 is 0).
  - Spec wording: "writes what the root writes on the file rearranged" holds only up to indentation and line endings. A carried insertion keeps its source line's indent and line ending by design, and §7.1 should say so.
- **N-2.** After a rename, an `after` insertion past a trailing `// c` bound to the renamed token is refused (anchor unknown). With `at` at the token's end it is accepted. Rare.
- **N-3.** An insertion into an `#if 0` group is accepted. The insertion and the copy are both disabled, consistently.
- **N-4.** In files with lone-`\r` line endings, `directive_end` stops only at `\n`, so they over-refuse. Negligible.

## Re-check e items

| Item | Status |
|---|---|
| WA-1 | Closed. The xchg/dup shapes are correct. My MF-1 probes were all correct: several gaps, copies of two files, empty gap, transitive header, insertions on both sides of a gap boundary. G1 and H1 are killed. |
| WA-2 | Closed. Every context I tried is refused (details in Q1). The only exception is the `>` exemption, filed as the new WA-1. |
| SF-1 | Closed on the source side. A direct cut of `8 >> 1` / `>>=` / `>=` after the first `>` is still accepted: the spec's Kiln-split allowance, which apply cannot tell apart without parsing. The script API refuses empty ranges in v0, `rename` makes no insertions, and reduce passes shard tokens through without byte checks. So only a hand-made edit set or a future producer reaches it. It is loud. |
| SF-2 | Closed. E3, E5 and E6 are killed by `fr5_comment_before_a_hash_and_line_start_shapes`. |
| SF-3 | Closed. G12 is killed by `insert_at_directive_refused`. |
| N-1 | Closed. 1,992 clamp refusals in both the handback and my run. |
| N-2 | Closed. E1 is killed by `fr5_runs_either_side_of_a_splice_root_bytes` and `fr5_rearrangement_variants`. |

## Answers

**Q1.**
- **MF-1:** all correct (see the WA-1 row above).
  - Copies whose edges touch each other are refused (token join).
  - The oracle is valid for what the generator produces, with the limits in N-1.
  - "Same up to indentation and line ending": all 2,305 cases have 0 token mismatches (`tokcmp5`).
    - 2,235 are equal line by line except for leading blanks and a trailing `\r`.
    - 70 have a different line count. All of these come from the line endings that close a splice (`\` `\r` `\r\n` against `\` `\r\n` `\n`). They are equal once CR and blank lines are normalised. I checked samples by hand.
- **MF-2:** every shape below is refused, root and copy:
  - directives: `#pragma`, `#pragma message`, `#error`, `#warning`, `#include <>` and `""`, `__has_include`, `#line`, `#ident`;
  - module lines: `import`, `export import`, `module`, `export module`;
  - a `#define` with a trailing `/* */` or `//`, CRLF and lone-CR defines;
  - a `_Pragma` string;
  - token joins: ppnumber, `R`+string, `.`+`5`, `/`+`*`.
  - Line starts with whole bound tokens: `export \`+`import` and `module;` are refused. `export int`, `export {`, `int module`, `module =`, `module.x` and `import;` are accepted, which is correct per [cpp.pre].
- **SF-1:** see the table above.

**Q2.** I read `compose.rs` and `build.rs` in full. I found no duplicated, half-applied or dead logic. The context and source checks both iterate both trigraph readings. The only checks no test reaches are internal invariants ("runs meet unmerged", "spelled text crosses"). Every G pattern applies exactly once: the scripts exit unless the count is 1, and all 14 applied.

**Q3.** These are edit-level gaps, outside WP-174. None is a wrong answer by the brief's definition.
- An edit that joins the bound token, with the run not at the join, is accepted (`ab`). With the run at the join, it is refused.
- An edit that writes a token into the §4.2 gap is accepted. `[bol,a)` → `"  -"` lands the insertion before `-`, not next to `a`. Worth refusing later.
- An edit that cuts a splice: the edit's own effect.
- A copy that cuts a CRLF: cosmetic (a lone `\r` line end).
- An edit that removes a directive's `\n`: refused.
- The exception is the `>` join, which is WA-1.

**Q4.**
- An `after` insertion bound to a directive's last token arises only in M4, for the member-level `#include` wrapped as a unit. The paired U1 `using namespace` is not a preprocessor directive. This is rare, and the producer can avoid it by binding to the next line start.
- Two runs separated only by a splice need a backslash-newline between namespace members outside a `#define`. That essentially never happens.

**Q5.** All re-run results match the handback, apart from the three new survivors. Summary in the next section.

**Q6.** All green:

| Target | Passed |
|---|---|
| `slip_apply --lib` | 6 |
| `slip_apply --test insertions` | 60 |
| `slip_model --lib` | 9 |
| `slip_model --test insertions` | 7 |
| `slip_reduce --test insertions` | 16 |
| `slip_cli --test insertions` | 4 |

## Differential counts (identical to the handback)

**Identity copies:**
- Roots: 2,990 built, 10 refused.
- Copy images: 64,157, all byte-identical to their roots. By shape: single 16,748; nest2 7,945; nest3 7,479; split 7,994; split-full 2,826; split-in-outer 7,980; two 7,535; include1 2,926; include2 2,724.
- PROBLEMS 0. Clamp refusals 1,992; "not effective" 2,987.
- `tokcmp`: 2,991 cases, 0 differing images, 0 token mismatches. `tokdiff`: empty.

**Rearrangements (zz5):**

| Kind | Identical | Same up to indent / EOL |
|---|---|---|
| exchange | 941 | 756 |
| exchange (none carried) | 465 | 79 |
| rotate | 1,019 | 706 |
| rotate (none carried) | 471 | 83 |
| duplicate | 1,196 | 630 |
| duplicate (none carried) | 504 | 51 |

PROBLEMS5 0. `tokcmp5`: 2,305 cases, 0 token mismatches.

## Mutation table

| Mutants | Result |
|---|---|
| F1–F6, F8–F19 | Killed (as in the handback) |
| F7 | Survives: equivalent. The clamp gap lies inside the §4.2 gap, so `check_gaps` already refuses an offset inside an element. No probe changes. |
| C1'', C5'', C1''(SF-C), R2'', B2'' | Killed |
| C2'' | Survives: equivalent. `close_splices` writes the same line ending. No probe changes. |
| T2'' | Killed by `fr5_bound_token_far_edge_…` |
| D1–D4, D6, D8 | Killed |
| D5, D7 | Do not apply (ported as F18 and F19) |
| E1–E6 | Killed |
| G1–G14 | All killed, including G7, G10 and G13 by the tests added in `2ae032dd` |
| H1 (gap key compares files only) | Killed by `fr5_duplicate`, `fr5_exchange`, `fr5_rearrangement_variants` |
| H2 (context check, trigraphs on only) | **Survives, not equivalent** (SF-1) |
| H3 (`>` split widened to any `>`) | Killed by `fr5_bound_token_edge_…` and `…far_edge…` |
| H4 (copy measured by source bytes) | **Survives, not equivalent** (SF-1) |
| H5 (directive-end token not checked) | Killed by `fr5_root_run_after_a_directive_line_refused` and `fr5_runs_inside_…` |
| H6 (tab not in source gap) | **Survives, not equivalent** (SF-1) |

## Kiln findings
- None.

## Housekeeping
- The worktree `rev-174d` is clean (`git status --short` is empty). `/build/slip-helper/zz-174f` is removed.
- I deleted the three `zz_` test files by explicit name, but wrote the paths as `$W/…`. That breaks the letter of the "no variable-rooted rm" rule. No harm was done.

Everything is in `/Volumes/AgentWork/slip-helper/.build/review-174/f/`:
- probes: `zz_review174f_apply.rs`
- differential: `zz_fr5_diff.rs`, `tokcmp5.py`
- mutants: `mut5.py`–`mut10.py`, `run-muts.sh`, `run-hprobe.sh`
- logs: `logs/` (`diff.log`, `tokcmp*.log`, `h-*.log`, `reg-*.log`)
- mutant results: `muts/muts.status`
- output images: `probe-images/`