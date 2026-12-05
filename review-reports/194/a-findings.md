**Verdict: FIX.** Six problems need fixing before WP-194 merges. Three are wrong answers, one is a refusal that can never be cured, and two are major findings. A seventh finding (F6) needs your ruling, because it is a gap in the spec rather than in the code. The probes are committed in the worktree as `84ac5333e`, at `crates/slip_refactor/tests/zz_review194.rs`. The seven `zz_f*`/`zz_routine*` tests each fail on `c3e794c3f`.

## Findings

**F1 — WA: a stayer is silently moved when `inline` is written by a read-only macro.**
- Repro: `dep/cfg.h` has `#define INL inline`. `a.h` has `INL namespace legacy { inline int s(){…} inline int m(){…} }`, with `stay legacy::s()`.
- Result: `INL namespace acme { inline int s() … } INL namespace acme { inline int m() … }`.
- Clang: the pre-image compiles `static_assert(&legacy::s)`; the post-image fails with "use of undeclared identifier 'legacy'".
- Class: two parts of the code decide the same M4 fact with different tests.
  - `plan_blocks` treats the opening as macro-written if any of its tokens comes from a macro, so it renames the root.
  - `plan_wraps` (`is_owned_macro_opening`) does so only if every macro token is in an owned file, so it allows M4 and drops the leading half.
- Fix: one predicate, shared by both.
- Test: `zz_f1`. The surviving mutant M9 (see the table) belongs to this class.

**F2 — WA: the runs of an owned-macro block that stays whole are read from one unit's parse.** This breaks deliverable 1 and 09 §5.2.
- Repro: `h.h` has `BEGIN_NS s1 MAYBE s3 END_NS`, then `BEGIN_NS m END_NS`.
  - Under `-DA`, `MAYBE` expands to `inline int s2()`, a stayer; otherwise it expands to nothing.
  - There are two TUs: `a.cpp` built with `-DA`, and `b.cpp` without it.
- Cause: `compute_all_stayers_runs` uses the unit's direct members.
  - Observer A wraps `[s1..s3]` as one run; observer B wraps `[s1]` and `[s3]` separately.
  - Reduce takes the union of the claims, so the post-image has `} namespace acme {\nMAYBE\n} namespace legacy {`.
- Clang with `-DA`: `&legacy::s2` fails with "did you mean 'acme::s2'". The same shape as a plain block that is not written by a macro (`p24b`) is correct, because the fold computes those runs.
- Test: `zz_f2`.

**F3 — WA: a refusal with an empty pin set never converges.** This goes against 09 §5.3, "A refusal pins something".
- Repro: a root with no movers is Mixed only because of a skipped `#ifdef` group, and it holds a stayer that crosses a macro boundary (`PRE s()`). The result is `refuse(crossing) a.h:8:1 pin none`.
- The `move-conditional-split-refused` case shows the same thing: after its pins `m1`, `m2` are made `stay`, it gives `refuse(conditional_split) a.cpp:3:1 pin none`.
- Cause: `plan_wraps`, in both the wrap-refusal arm and step 2b, pushes a refusal even when `collect_block_movers_or_root` returns nothing. The spec says to keep the root whole (M2) in that case.
- Test: `zz_f3`.

**F4 — MF (changes the ABI): a header synthesised for an owned-macro opening drops its attributes.**
- Repro: `#define BEGIN_NS namespace __attribute__((visibility("hidden"))) legacy {`. The wrap halves come out as plain `} namespace legacy {` and `} namespace acme {`.
- readelf: `legacy::s` and `acme::m2` both go from HIDDEN to DEFAULT.
- The verify step's enclosing row should flag it, but the wrap is wrong.
- The synthetic `inline` is not tested either: mutant N3 survives.
- Fix: refuse when the macro-written header has tokens other than `inline namespace name {`, or copy the header ranges from the macro body.
- Test: `zz_f4`.

**F5 — WA (contrived): copying the header range repeats directives inside it.**
- Repro: `namespace legacy\n#pragma push_macro("X")\n#undef X\n#define X 2\n{…}\n#pragma pop_macro("X")\nstatic_assert(X == 1);`. The pre-image compiles.
- The post-image has three `push_macro` and one `pop_macro`, so clang reports "static assertion failed due to requirement '2 == 1'".
- Fix: refuse (`directive`) when `[open_offset, body_lo)` holds a directive.
- Test: `zz_f5`.

**F6 — MF, a gap in the spec (needs your ruling).**
- Repro: `a.h` has `namespace legacy { inline namespace v1 { s } }`, all stayers, so it is left alone. `b.h` reopens it without `inline` and holds a mover `m`.
- Result: `namespace acme { namespace v1 { m } }`. In the pre-image `legacy::m` resolves (clang only warns that the inline namespace was reopened without it). In the post-image `acme::m` fails with "did you mean 'acme::v1::m'".
- 09 §5.3 `inline_reopening` only covers a first opening in a read-only file. A first opening in an owned file that stays has the same effect.
- Test: `zz_f6`.

**F7 — MF: the routine does not meet 08 §4.9 as the spec claims.**
- **Rule 4.** `plan_wrap_member` takes no ownership input and treats any macro-written opening as an owned macro. On a `BEGIN_NS`-style opening it returns a synthesised Wrap instead of refusing `macro_body` (`zz_routine_macro_opening_rule4`).
- **Rule 1.** A run inside a nested opening always gets the full wrap, which leaves an empty block.
- **Rule 2.** The outer name is a fixed identifier fixed at map time. The routine needs a parsed unit, so it cannot be lowered in reduce or combined with a rename under another guard.
- **Reasons.** It refuses with `conditional_split` and `linkage_block` where 08 says `directive` and `category`.
- **Keys.** The name pieces carry no key.

**Smaller findings (SF):**
- M7 (ranks swapped) is caught only by a test that checks the rank values directly. Halves that share an offset always differ in side, so rank never changes the output.
- 09 §5.4 says "never share an offset", but it is false: the trailing half after an `#include` and the next run's leading half do share one (`p08`, `p08b`). Apply writes them in the right order and the result compiles.
- `p19`: a stayer that uses a namespace alias declared in the block (moved to `acme`) does not compile after the wrap. Requalifying it is WP-195's job; it should cover this.
- The handback's note on WP-174 FR11 (an `#include` with a trailing comment) still applies.
- Cost guide: there is one basis lookup per member of every mixed opening, and refusal classification scans members once per refusal. I did not measure the 10% budget on `lib/Support`.

## Answers

1. **Wraps on real shapes.** Beyond the existing cases, I built 20 probe images: `p01`–`p03b`, `p04b`/`p04c`, `p08`/`p08b`, `p09` (two `-D` views), `p12`–`p14c`, `p16`, `p17`, `p20`, `p21` and `p24b`. Each compiles with `clang++-19 -std=c++20` in every view. `static_assert` checks pass for stayers in `legacy` and movers in `acme`, negative checks pass, and the hidden friend and ADL calls resolve. The exceptions are F1, F2, F5 and `p19`.
2. **M4 and run boundaries.** A skipped group, `#pragma`, `_Pragma` or an empty macro between the brace and the run correctly gives the full wrap (`p14*`); comments are handled. A run is never extended across anything but white space or comments, except through the union of observers' members, which is correct. The owned-macro path does read runs from one unit's parse (F2), and the M4 decision is made by two different predicates (F1).
3. **Header copies.** Correct for `inline`, `namespace [[deprecated]] x`, a GNU attribute before the name, `a::inline v1`, and an attribute macro after the name. (`[[deprecated]] namespace` is ill-formed C++, so I tested the legal form.) An opening written by a macro loses its attributes (F4). A namespace alias declared inside is not part of the header. Directives inside the header range are repeated (F5).
4. **The refusals.**
   - The pins cure `inline_reopening`, `inline_mismatch`, `mixed_expansion`, `mixed_declaration`, `include_split`, `linkage_block`, `macro_body` and `crossing`.
   - `conditional_split` does not converge (F3).
   - One refusable shape is accepted silently: F6.
5. **Insertions.** No coincidence with WP-193's rename edit. The shared offset after a directive is ordered correctly. I found no case where apply's line or indentation rule changes how clang reads the result.
6. **The routine's contract.** No, not as specified (F7). Its signature assumes the migration: a fixed name with no key, and a parsed unit.
7. **Mutants.** Table below.

## Mutants

| ID | Mutant | Result | Non-zz test that kills it |
|---|---|---|---|
| M1 | Leading half dropped (stayer's bytes moved) | Killed | `relocate_wraps::adv_m3_m4_combined_comments_directives_chains_and_multi_to` |
| M2 | Run spans a directive (fold) | Killed | `driver_runs_all_m4_m1b_cases` |
| M3 | Reopened header without its attribute (synthetic header always) | Killed | `adv_header_copies_attributes_inline_and_macros` |
| M4 | Empty root block written (M4 off) | Killed | `adv_m3_m4_combined…` |
| M5 | Wrap halves not grouped | Killed | `adv_atomic_insert_group_and_consulted_kind40` |
| M6 | M4 applied below the root's opening | Killed | `adv_m3_m4_combined…` |
| M7 | Ranks swapped | Killed (literal rank check only) | `wrap_routine_one_member` |
| M8 | `#include` trailing half at the token's end | Killed | `adv_includes_at_member_level` |
| M9 | Owned-macro M4 guards removed in `plan_wraps` | **Survived**; the named `move_owned_macro_block_name_votes` does not kill it | none; a `p04c`-shape test would |
| M9b | Same, plus the `plan_blocks` guard | Survived (behaves like the original) | none |
| M10 | `conditional_split` guard disabled | Killed | `adv_conditionals_and_multi_observer` |
| M11 | `inline_reopening` guard disabled | Killed | `adv_inline_refusals_cross_observer_and_variants` |
| M12 | `inline_mismatch` guard disabled | Killed | `adv_inline_refusals_cross_observer_and_variants` |
| M13 | `linkage_block` reported as `include_split` | Killed | `driver_runs_all_m4_m1b_cases` |
| M14 | Crossing guard disabled | Killed | `adv_macro_members_crossing_and_owned_macro_blocks` |
| M15 | `root_can_rename` guard disabled | Killed | `relocate_blocks::fr1_w4_p18_p11c_p20c_p06b_and_variants_empty_local_movers_keep_and_converge` |
| N1 (Q1) | Whole macro invocation of several stayers treated as partial | Killed | `adv_macro_members_crossing_and_owned_macro_blocks` |
| N2 (Q2) | M4's byte reader ignores block comments | Killed | `adv_m3_m4_combined…` |
| N3 (Q3) | Synthetic header drops `inline` | **Survived** | none |
| N4 (Q4) | Wrap refusal's pin set emptied | Killed | `adv_conditionals_and_multi_observer`, `driver_runs_all_m4_m1b_cases` |
| N5 (Q5) | Leading half's side set to after | Killed | `wrap_routine_one_member`, `driver_runs_all_m4_m1b_cases` and others |

My first attempt at M10 was wrong (it disabled only one clause of the condition); the corrected one is killed. Every mutant was applied alone and reverted, and the SHA-256 of each file was checked after restoring.

Everything is in `/Volumes/AgentWork/slip-helper/.build/review-194/`: the post-images are under `out/`, the clang checks under `chk/`, and the mutant script and logs under `mut/`. `/build/slip-helper/zz-review194` has been removed.