## Re-check g of WP-174 fix round 6 (head `1fba8dac`)

### Verdict: do not merge as-is

By the brief's standard, WA-1 is narrowed but not closed as a class. Two families still accept an edit that formed or cut a punctuator, and in the output clang reads a different token sequence from what the edit set says. Both families are reachable only through an edit that cuts a token or copies part of a `>>`. Today's producers make neither, and no producer makes insertions yet. One of the cases compiles when it should not, so it is a silent wrong answer.

There is one alternative to fixing them: a coordinator ruling that names these two shapes in §7.1 as limits. Everything else is clean:
- The CRLF fix holds.
- SF-1, SF-2 and N-1 are closed.
- Every mutant from G, H and I is killed.
- The regressions pass.

### Wrong answers (must-fix, or name them in §7.1)

**WA-g1. A partial copy of the source's own Kiln-split `>>` is accepted as split wherever it lands.**
- The `one_text` condition holds because the two bytes are one piece at consecutive offsets. But the split is Kiln's reading of the source's context, not of the place the copy lands. The spec's one-text wording permits this too, so the gap is in §7.1 as well.
- Repro:
  - pre: `template <class T> struct A {};\nA<A<int>> x;\nint v = 8 Q 1;\n`
  - edit: Q becomes `[copy(g, g+2)]`, where g is the `>>`.
  - insertion: `before` at g+1, bound to (g+1, g+2), or `after` bound to (g, g+1).
  - Accepted: `int v = 8 >\n/*INS*/\n> 1;`
  - The edit alone writes `8 >> 1`, which clang compiles. The image gives `error: expected expression`.
- Variants, all accepted:
  - `>>=` copied: `v >\n/*INS*/\n>= 1`
  - `int>>` copied
  - the copy inside an insertion's own text: `int w = 8 >\n/*INS*/\n> 1;`, a clang error
  - `>=` copied (that source is itself a clang error)

**WA-g2. Left context: an edit that cuts the token before the split.**
- The check reads the split from the post-image text, so a punctuator the edit shortened looks like a template close.
- Repro, silent:
  - pre: `X<&S::operator->> x;`
  - edit: delete the `-`; run before the last `>`.
  - Accepted: `X<&S::operator>\n/*INS*/\n> x;`, which compiles.
  - The edit alone, `operator>>`, is a clang error (`expected '>'`). This is a silent mismatch.
- Repro, loud (digraph):
  - pre: `bool b = a<:0:>>1;`
  - edit: `<:0:` becomes `[0]`.
  - Accepted: `a[0]>\n/*INS*/\n>1`, a clang error.
  - The edit alone, `a[0]>>1`, compiles.

**Possible fixes:**
- Allow the split only where the source lexing of that file has the same `>>`, `>=` or `>>=` at those offsets, and the edit did not cut a token before it. This closes WA-g2.
- Allow it only at the root and through chains of identity copies. This closes WA-g1, but over-refuses wraps.
- Or rule them as named limits in §7.1.

### Should-fix
- **SF-g1 (J1).** Replacing `one_text(lo, hi)` with `one_text(p-1, p+1)` survives every non-`zz` test, and the base is stricter than that.
  - It fails open:
    - `[copy(>>), "="]` is accepted as `v >\n/*INS*/\n>= 1`;
    - deleting ` 0 ` in `v > 0 >= 1` is accepted as `v >>\n/*INS*/\n= 1`.
  - The base refuses both. Add them as tests.
- **SF-g2 (J4).** Removing the `from(out, at)` before the main-loop push survives. It fails closed: two renames around a real split (`A<A<long>\n/*INS*/\n> y;`) are refused, at the root and at the copy, where the base accepts them. This is a test gap.
- **SF-g3 (J3).** Ignoring the piece id when `origin` merges entries survives. I did not settle whether it is equivalent.
  - Ten targeted probes found no difference from the base:
    - an identity copy at the split edge, with and without an insertion inside it;
    - a `>` copied from a second file at the same offset;
    - copies inside `>>=`.
  - My reading: the entries a copy brings are added raw by `append` and never merged, and a copy holding no insertion carries no source at all. So a merge across pieces would need two tracked texts meeting at consecutive offsets, which I could not build.
  - Either the implementer shows it is equivalent in a comment, or adds a test.
- **SF-g4. Over-refusals.**
  - **The requalifying wrap.** `[l("::"), copy(A<int>)]` inside `A<A<int>>`, with the run at the split, is refused while the root builds. Under the looser rule it gives the correct `A<::A<int>\n/*INS*/\n> x;`. This shape is close to the migration's own requalification.
  - **A splice in the gap.** A `>\⏎>` with the run inside the splice gap is refused ("token lies between").
  - **A trigraph splice.** `??/` at g+1 is refused, though it is accepted at g+5.

### Notes
- CRLF cosmetics:
  - an `after` insertion with `at` in the middle of a CRLF now writes `#define X 1\r\r\n…`;
  - with no EOL after a CRLF line, an LF is inserted;
  - with a lone CR, an extra `\r\n` is written.
  - clang reads all of them correctly.
- N-4: a lone CR before a directive line is over-refused.
- The trigraph image (sp-tg) passes `clang++-19 -std=c++14 -trigraphs -fsyntax-only`, and root and copy are byte-identical.

### Re-check f's items
| Item | Status |
|---|---|
| WA-1 | Partially closed. The 40 shapes, two adjacent copies, the literal joins, the digraph joins and the post-join deletions are all refused. WA-g1 and WA-g2 remain. |
| SF-1 | Closed. H2, H4 and H6 are killed by `fr6_trigraphs_off_reading_tab_gaps_and_measured_edits`. |
| SF-2 | Closed. The CRLF `dle` cases are now accepted and correct, and the 9 differential root refusals are gone. |
| N-1 | Closed: the §7.1 wording is in. |

### Q1. Is WA-1 closed as a class?
No: see WA-g1 and WA-g2. What I tried and how it came out:
- **Indentation bytes:** these carry no source, so `one_text` is false and the shape is refused. The copy-edge case in an insertion's indentation is correct.
- **A copy of a copy:** consecutive offsets under a different piece id are refused.
- **Splices:**
  - a splice inside `>\⏎>` from the source is accepted and correct when the gap is empty;
  - a splice built by literals or copies is refused.
- **Trigraphs:** accepted and correct at g+5, over-refused at g+1.
- **Digraphs and `<=>`:**
  - joins forming `%>`, `:>`, `->`, `<=>` or `??` are refused, as are `<:`, `<:::` and `<::>`;
  - `<::n::x` is accepted and correct;
  - `<` followed by `>`, and `>>` followed by `>`, are accepted with correct tokens.
- **An identity copy with an edit inside it:** a rename inside is identical to the root.
- **Identity copies and a literal `>` at the split:** refused alike at the root and the copy.

### Q2. The named exception
**Producers.** The only producer I found is the script API's `copy(range)` over a split-aware node range. In `A<A<int>>`, the inner template-id's range ends at the split `>`, so a copy of it, or a wrap that requalifies it, puts the copy's edge at the split. The reducer passes pieces through as P2 and makes no boundaries of its own. I found no include or macro copy in apply that ends inside a `>>`, but I did not exhaust the macro paths. Today no producer makes insertions at all.

**Strict rule or looser rule.** I recommend the looser rule (same file, consecutive source offsets, any piece):
- Under the looser rule, every named-exception shape gives the root's bytes (I ran it as mutant L):
  - edge at the end of the copy;
  - edge at the start;
  - two copies meeting at the split.
- The wrap gives the correct output.
- Two adjacent copies of the source's own `>>`, placed elsewhere, give `8 >\n/*INS*/\n> 1`. These are the same bytes the strict rule already accepts for a single copy (WA-g1), so the looser rule adds no new wrong answer.
- Under L, only the implementer's two strict-shape tests fail, as expected: `fr6_greater_formed_by_the_edit_refused` and `fr6_kiln_split_accepted_from_one_text`.
- Neither rule closes WA-g1 or WA-g2.

### Q3. CRLF
- **compose.rs readings I checked:**
  - `splice_open`
  - `settle` (`line_start`, `ends_line`)
  - `indent_and_eol` (`\n` only, so cosmetic)
  - `splice_len`
  - `comment_at`
  - `quoted_end`
  - `ucn_end`
  - `next_token`
  - `raw_string_end`
  - `scan`
  - `directive_end`
- **build.rs** has no line-end readings.
- **Results:**
  - All accepted CRLF images pass clang, and their tokens equal the LF forms'.
  - `\r\n` at end of file is fine.
  - A lone CR does not end a directive, and a `//` comment ends at a lone CR, as clang reads them.
- **No accepted LF image changed.** `directive_end` differs only at `\r\n`, and f's probes show no change on LF input.

### Q4. Mutation table
Every killer is in `--test insertions`; `--lib` killed none.

| Mutant | Description | Result | Killer |
|---|---|---|---|
| G1 | sort across gaps | killed | fr5_duplicate/exchange_keeps_the_copies_order, fr5_rearrangement_variants |
| G2 | second-run anchor not moved | killed | fr5_after_insertions_bound_across_a_run_meet |
| G3 | context check off | killed | 7 tests (fr5 and fr6) |
| G4 | context check trigraphs off only | killed | fr5_runs_inside_a_directive_comment_or_literal_refused |
| G5 | context token join passes | killed | fr5_rearrangement_variants, fr5_runs_inside…, fr6_greater…, fr6_kiln_split… |
| G6 | punctuator edge check off | killed | fr5_bound_token_(far_)edge…, fr6_greater…, fr6_kiln_split… |
| G7 | token ends not checked | killed | fr5_bound_token_far_edge_inside_a_punctuator_refused |
| G8 | no Kiln split | killed | fr5_bound_token_edge…, fr6_greater…, fr6_kiln_split… |
| G9 | empty gap in a token | killed | same as G8 |
| G10 | no UCN identifiers | killed | fr5_bound_token_far_edge… |
| G11 | no trigraph escape in literals | killed | fr5_runs_inside… |
| G12 | raw strings not read | killed | fr4_clamp_gaps_and_insertion_gaps_refused, insert_at_directive_refused |
| G13 | anchor unknown across a copy | killed | fr5_after_anchor_known_across_a_copy, fr6_trigraphs… |
| G14 | copies not measured | killed | same as G13 |
| H1 | gap key file only | killed | fr5_duplicate/exchange…, fr5_rearrangement_variants |
| H2 | context check trigraphs on only | killed | fr6_trigraphs_off_reading_tab_gaps_and_measured_edits |
| H3 | kiln split any greater | killed | fr5_bound_token_(far_)edge… |
| H4 | copy measured by source bytes | killed | fr6_trigraphs… |
| H5 | directive end token not checked | killed | fr5_root_run_after_a_directive_line_refused, fr5_runs_inside…, fr6_crlf_line_ends_read_as_lf |
| H6 | tab not in source gap | killed | fr6_trigraphs… |
| I1 | split at a piece boundary | killed | fr6_greater…, fr6_kiln_split… |
| I2 | split needs offsets only | killed | fr6_greater…, fr6_kiln_split… |
| I3 | split needs one piece only | killed | fr6_greater_formed_by_the_edit_refused |
| I4 | CRLF read as two characters | killed | fr6_crlf_line_ends_read_as_lf |
| J1 | `one_text` only at the cut (p-1..p+1) | **SURVIVES**, fails open | SF-g1 |
| J2 | `merge_runs` drops the `src` entry after a run | survives, equivalent (every later byte is re-marked by `origin`; no probe changed) | none |
| J3 | `origin` merges across piece ids | **SURVIVES**, undetermined | SF-g3 |
| J4 | own text not re-marked after an edit | **SURVIVES**, fails closed | SF-g2 |

### Q5. Regressions
All pass:

| Crate | Target | Passed |
|---|---|---|
| slip_apply | --lib | 6 |
| slip_apply | --test insertions | 64 |
| slip_model | --lib | 9 |
| slip_model | --test insertions | 7 |
| slip_reduce | --test insertions | 16 |
| slip_cli | --test insertions | 4 |

### Differential counts
These match the handback exactly.
- **Roots:** 2,998 built, 2 refused.
- **Images:** 64,327, all byte-identical:

  | Shape | Images |
  |---|---|
  | single | 16,807 |
  | nest2 | 7,926 |
  | nest3 | 7,499 |
  | split | 8,040 |
  | split-full | 2,834 |
  | split-in-outer | 8,025 |
  | two | 7,528 |
  | include1 | 2,925 |
  | include2 | 2,743 |

- **Problems:** 0. There were 2,059 clamp refusals and 3,006 "not effective" cases.
- **Token comparison (`tokcmp`):** 2,999 cases, 0 differing images, 0 token mismatches.
- **Rearrangements:** 0 problems. The token comparison covered 2,347 cases with 0 mismatches.

  | Kind | Identical | Same up to indentation and EOL |
  |---|---|---|
  | exchange | 922 | 760 |
  | exchange (none carried) | 466 | 92 |
  | rotate | 996 | 718 |
  | rotate (none carried) | 473 | 88 |
  | duplicate | 1,201 | 636 |
  | duplicate (none carried) | 508 | 53 |

### Files and cleanup
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-174/g/`:
- the probes: `zz_review174g_apply.rs`;
- the scripts: `run-probe.sh`, `run-diff.sh`, `run-muts.sh`, `run-L.sh`, `run-jprobe.sh`, `run-q5.sh`;
- the mutants: `mut9.py` to `mut12.py`;
- `logs/`, `muts/muts.status` and `probe-images/`.

The worktree's `zz_` files were deleted by explicit path and `/build/slip-helper/zz-174g` was removed. `git status --short` in rev-174d is empty, and HEAD is still `1fba8dac`.