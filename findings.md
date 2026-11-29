**Review of WP-188 (PR #44, head `f1cf4787`): G-str and `OVLY` 2**

## Verdict
**Do not merge as trusted base yet.** I found one wrong answer, and it goes straight to the WP's own question: verify accepts a string change that the edit does not explain. The fix is small. One mutant of a trusted-base condition also survives with no test killing it, and I show the wrong answer it allows. I found no way for an accepted string to hide a binding change. The overlay reader and the span guard are sound. Deliverable 0 is done.

## Wrong answers

**WA1. A space beside a marked run can be added or removed without the edit explaining it.** The overlays were built by the real `slip_apply::build`, not forged.

- **Pair A1 (space added before the run):**
  - pre `ASSERT(0==legacy::f());`, post `ASSERT(0== acme::f());`
  - edits: `namespace legacy`→`namespace acme` (literal), `0==`→`0== ` (literal), `legacy::f`→Spelled(K,`acme::f`)
  - clang -E: pre `fail("0==legacy::f()")`, post `fail("0== acme::f()")`. The edit explains only `"0==acme::f()"`.
  - Slip: **Verified**, `strings_changed` 1.
- **Pair A2 (space added after the run):**
  - pre `ASSERT(legacy::f()==0)`, post `ASSERT(acme::f ()==0)`
  - edit `()==0`→` ()==0`
  - clang -E: `"legacy::f()==0"` → `"acme::f ()==0"`
  - Slip: **Verified**.
- Both sides pass `clang++-19 -std=c++20 -fsyntax-only`.
- Control pair A5: the same kind of space change between two unmarked tokens gives Mismatch, as it should.
- **Cause.** The separator `s_j` next to a marked run is never written (`crates/slip_digest/src/relax_str.rs:372`, `k > start && sep_before[k]`; the marker is pushed at :360). This follows the note, `spec/digest.md:2230-2231`.
  - The soundness row "white space … Beside a marker it is file bytes outside every span (equal by the guard)" (note §4.4, line 257) is false when another span is adjacent to the markable one.
  - The guard allows adjacent spans, and `push_span` (`crates/slip_apply/src/compose.rs:487`) keeps them separate.
  - `spec/verify.md:3018-3020` ("outside the names … byte-for-byte what it was") is false as written.
- **Fix (must-fix MF1).** Write the separator next to a marked run as well. In the honest case those bytes lie outside the markable span, so they are equal and nothing is lost.
  - Amend the note §4.2 and §4.4 and `spec/digest.md` §9 condition 5.
  - Add A1 and A2 as pairs. A forged overlay with an adjacent insertion span is the same attack.

## Must-fix
- **MF1.** WA1, as above.
- **MF2. Condition 4 (alignment) has no killing test.**
  - My mutant: a token that fails to align still counts, and the `cursor != len` check is dropped (`relax_str.rs:315-333`). The full `gstr` suite passes (18/18).
  - Under that mutant, pair G4 is **Verified** with an unexplained change:
    - pre `ASSERT(legacy::f() + ca\⏎fe+1 == 1)`, an unmarked token with a line splice in it
    - post `ASSERT(acme::f() + ca\⏎fe + 1 == 1)`
    - clang -E: `"legacy::f() + cafe+1 == 1"` → `"acme::f() + cafe + 1 == 1"`
  - Unmutated, the same pair gives Mismatch.
  - Add this pair, or a UCN-identifier pair, to `gstr.rs`.
  - Neon's "G4 killed by `gstr_whitespace_outside`" holds only for a different form of the mutant: its pairs always align.

## Should-fix
- **SF1. Mutants that survive but appear masked** (I found no pair that tells them apart; add a test or record each as equivalent):
  - R1, any-match in place of all-match (`spelling.rs:262-266`): masked by §10.2 post `held` plus `stream'` equality.
  - R2, the check for an unresolved name answering the pre range dropped (`spelling.rs:253`): masked by post `held`.
  - R3, `count == 1` → `>= 1` (`relax_str.rs:128`): with two obligations at one range, one must fail.
  - R7, the scratch-space and clean-load check dropped (`relax_str.rs:281`): a scratch file maps to an empty path. A re-encoded file is untested.
  - G5, a partly covered token marked (`relax_str.rs:296-298`): equivalent, because the run-boundary check catches it.
- **SF2. The KG5 corpus count is missing.**
  - "Done when" asks for "the corpus count for the §4.2 alignment". The handback gives a synthetic probe of 6 literals (`docs/wp/WP-188.md`, STOP counts).
  - My Q3 result makes the risk low, but the count is still owed.
- **SF3. The note's wording on the post range is looser than the code allows.**
  - A markable post range only has to be an obligation range. Under §10.2 that is answered by any reference ending at `hi`, so the post range may hold more than one name (Spelled `(acme::f)`, `0 + acme::f`).
  - No wrong answer follows: the marked bytes are the edit's own text, and code changes are caught by `stream'` (B1 and B2 gave Mismatch).
  - Note §4.2's "the pre range is one name … that denoted what the post range is declared to denote" should say the check is one-sided.

## Notes
- **N1.** `check_pre_string_claims` keys under `ReadOnly::EVERY_FILE` (`spelling.rs:239`), but §10.2 says "the run's ownership". With no rules in the pre space this has no effect today; say so in the spec.
- **N2.** Spans are per edit, not per piece (`compose.rs` `record_replace_span`). A multi-piece edit is therefore never markable, which agrees with the note. `spec/edits.md` §7.1 says "per landed top-level piece"; align the wording.
- **N3.** `markers` in the report counts changed string sites (literals), not markers. A literal with two markers counts as 1. The note's example agrees, but the field name misleads.
- **N4.** These shapes fail closed, at the cost of a finding:
  - a span on `legacy::g` inside `::legacy::g`;
  - a template-id span;
  - a requalified macro body forwarded through `XSTR` (C5).

## Answers
- **Q1. Can an unexplained string change be accepted?** Yes, through WA1 only. Everything else was refused or exact (clang -E checked on each):
  - refused: a second, unclaimed edit (neon); a change between unmarked tokens (A5); `#x #x` (C2); stringised-only argument (C4); `XSTR(OBJ)` with the macro body edited (C5); a spliced token (C8); a span on a template-id; a span inside a `::` prefix;
  - accepted and exact: `#__VA_ARGS__` with commas (C1); `#` with `##` on one parameter (C6); raw and escaped string arguments (C7); operator name; whole `::legacy::g` span.
- **Q2. Can an accepted string hide a binding change?** No.
  - The marked content replaces only the literal's row. `relaxed` equality requires every other byte of `stream'` to be equal, so each substituted copy is compared strictly.
  - D1: the argument is substituted twice, the second copy under a block-scope `using other::f`, and the post drops the qualifier. Run and printed, the binding changes (pre 2, post 3). Slip: Mismatch.
  - D2: ADL `f(v)` → `acme::f(v)`, same entity. Verified, correct.
  - Neon's `::f` pair: Mismatch.
- **Q3. The §4.2 conditions.**
  - Literals made with a line splice, `#` plus concatenation or `_Pragma` are never one made token: line splices fail alignment; `#x #x`, `"x" #x` and `#x ""` fail condition 3; `_Pragma` leaves no StringLiteral.
  - Kiln's stringised text matches clang's exactly on all 47 arguments in `.build/review-188/pairs/q3.cpp`:
    - white space collapsed to one space, comments, splices between tokens;
    - `"` and `\` escaped inside literals; raw strings, `u8`, `L'x'`, UCNs;
    - digraphs, `#__VA_ARGS__`, `XS(...)` pre-expansion, the empty argument, a stray `\`.
  - Alignment fails closed on spliced and UCN tokens.
  - Spans: a template-id fails closed; the template name alone is accepted; an operator name is accepted exactly; a qualified name with its own `::` is exact only if the span includes the `::`.
- **Q4. `OVLY` 2.**
  - The reader checks version (in both directions), bounds, non-empty spans, ascending and disjoint spans in both coordinates, and that v1 has no span and v2 has at least one.
  - A v1 reader refuses v2 ("newer than supported"). A v2 reader reads v1 as having no spans, so G-str does nothing.
  - Truncation is refused by the trailer. Overlap and out-of-range spans are refused by `validate`.
  - Through verify: a missing span gives Unverifiable (the guard); a shifted span gives Mismatch; a whole-file span gives Mismatch.
  - The only accepting forgery is WA1's adjacent-span shape. Spans of a file that is not loaded are not checked, but its tokens cannot appear in this parse.
- **Q5. Deliverable 0.** All done: S1, S2 (`job_parse_options_for`), the V case, N-a, N-b (`pre_alternates`), N-c (item 8). A3, B2, B6 and B7 are killed.
- **Q6. Mutants.** The table is below.
- **Q7. Regressions.** All green:

| Target | Result |
|---|---|
| `slip_cli --test gstr` | 18 passed |
| `slip_verify --test relaxed` | 18 passed |
| `slip_digest --test relaxed` | 14 passed |
| `slip_model --test editset` | 45 passed |
| `slip_model --test editset_properties` | 6 passed |
| `slip_apply --test compose` | 16 passed |
| `slip_apply --test write` | 50 passed |
| `slip_apply --test patch` | 10 passed |
| `slip_verify --lib` | 1 passed |
| `slip_cli --test verify_job` | 160 passed |
| `slip_cli --test args` | 22 passed |
| `slip_digest --lib` | 362 passed (the `counterfactual_oracle` flake did not occur) |

## Mutation table
| Mutant | Result | Killed by |
|---|---|---|
| A3, Marked tag 1→0 | killed | `s1_marked_and_unmarked_parts_are_distinct` |
| B2, `&[]` alternates at V | killed | `step_2r_derived_key_named_by_alternate_refused`, `step_2r_pre_image_alternate_refused` |
| B6, `job_parse_options_for` always on | killed | `wp187_step4_parse_options_and_production_invariance` |
| B7, `post_walk` `relax_on = true` | killed | same |
| G1, condition 1 dropped | killed | `gstr_strict_cases_nested_concat_sizeof_constexpr` |
| G2, condition 3 `end_loc` dropped | killed | the same, and `gstr_stop_condition_probe` |
| G3, condition 3 fully dropped | killed | same |
| G4, alignment failures ignored | **survived** | none (MF2) |
| G5, partly covered token marked | **survived** | none (equivalent) |
| G6, run-boundary check dropped | killed | `gstr_adversarial_partly_covered_and_run_boundary` |
| G7, marker without payload | killed | `gstr_adversarial_marker_payload_and_marks_distinct` |
| G8, `marks` not compared | killed | `step_2r_kills_m7_marks_mismatch_and_empty` |
| G9, "holds" from the post parse only | killed | `gstr_pre_range_other_entity`, `gstr_check_sizeof_swallow_one_span_and_two_spans` |
| G10, "holds" always true | killed | 5 gstr tests |
| G11, empty pre range markable | killed | `gstr_tree_form_no_ns_rule_and_insertion` |
| G12, containment in place of exact match | killed | 6 gstr tests |
| G13, span guard skipped | killed | `gstr_spans_lie_triggers_unverifiable_guard` |
| G14, unmarked stretches not written | killed | `gstr_whitespace_outside`, `gstr_outside_range` |
| G15, fold's strings/spans check dropped | killed | `wp188_fold_strings_report_and_strict_strings` |
| R1, any-match for the pre claim | **survived** | none (masked) |
| R2, unresolved-name check dropped | **survived** | none (masked) |
| R3, `count >= 1` | **survived** | none (masked) |
| R4, guard tail check dropped | killed | `guards::tests::check_overlay_spans_valid_and_invalid` |
| R5, decoder ascending/disjoint check dropped | killed | `overlay_v2_spans_round_trip_and_invariants` |
| R6, v2 decoder reads no spans | killed | same |
| R7, scratch/clean check dropped | **survived** | none (masked) |
| R8, claim from the pre parse only | killed | `gstr_obligation_fails` |

All mutants were reverted with `git checkout`.

## Kiln findings
None. Kiln's stringisation matched `clang++-19 -E` on all 47 arguments.

## Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-188/`:
- `zz_r188.rs`: the probe tests
- `mut.py` and `mut.log`: the mutation runner and its results
- `pairs/`: the clang pre/post files and `q3.cpp`
- `zz1.log` to `zz4.log` and `reg.log`: the probe and regression runs

The rev-188 worktree is clean (`git status --short` is empty), and `/build/slip-helper/zz-188` is removed.