**WP-175 FR6 re-check g (head `5ffffd25`): do not merge as trusted base**

FR6 closes WF1 for namespaces: every probe of a namespace opened in one file and closed in another moves correctly or fails closed. But the same class is still open for linkage blocks and class or specialisation bodies split across files (WG1, WG2). The round's open point is a real wrong answer (WG3). The new mover check turns `extern "C"` blocks inside the root into a hard error (WG4). There are two must-fix and three should-fix items. Every regression suite passes. There are no Kiln findings.

Worktree is clean (`git status --short` empty). Probes and logs are in `/Volumes/AgentWork/slip-helper/.build/review-175/g/`: `zz_probe_175g.rs`, `zz_probe_175f.rs`, `images/` (pre and post images for each case), `hand/`, `mut/`, and the grep scripts. `/build/slip-helper/zz-175g` has been removed.

## Wrong answers

**WG1 (must-fix): a linkage block split across files inside a root opening, with a stayer inside it.** Same class as WF1.
- Tree:
  - `lopen.h` = `extern "C++" {`
  - `lclose.h` = `}`
  - `x.h` = `namespace legacy {\n#include "lopen.h"\nstruct Y { int v; };\nstruct Q { int v; };\n#include "lclose.h"\n}`
  - `a.cpp` = `#include "x.h"\nint f(legacy::Y &y, legacy::Q &q) { return y.v + q.v; }`
- Policy: `stay legacy::Q`. One reading.
- Plan: x.h is Mixed, runs=[Q].
- Post x.h:
  ```
  namespace acme {
  #include "lopen.h"
  struct Y { int v; };
  } namespace legacy {
  struct Q { int v; };
  } namespace acme {
  #include "lclose.h"
  }
  ```
  The wrap's first `}` closes the `extern` block, not `acme`, so Q becomes `acme::legacy::Q`.
- Post a.cpp (`int f(acme::Y &y, legacy::Q &q)`): "use of undeclared identifier 'legacy'; did you mean 'acme::legacy'". Confirmed by hand with clang++-19.
- Also wrong: the `extern "C"` form, the block inside a nested `detail`, the block holding a nested `v2` with an S2 stayer, and an S2 stayer inside the block. Correct when the stayer is outside the block. When the close comes from a `.inc` file it fails closed.
- Cause:
  - `members.rs:372` (Pass 3a) and `:492` drop a member whose extent spans files, with no barrier and no error.
  - Pass 3b (`:439`) then records the block's inner units at their own spans.

**WG2 (should-fix, contrived): an explicit specialisation whose body spans headers.** It is a hole in the exemption.
- Tree:
  - `x.h` = `namespace legacy {\ntemplate <class T> struct P { T v; };\n}`
  - `y.h` = `#include "x.h"\nnamespace legacy {\nint w();\n#include "sopen.h"\nint v;\n#include "sclose.h"\n}`
  - `sopen.h` = `template <> struct P<int> {`
  - `sclose.h` = `};`
  - `a.cpp` uses `legacy::P<int>` and `legacy::w()`.
- No policy.
- Plan: x.h moves; y.h is AllStayers. `P<int>` is unrecorded and exempt from MoverUnknown, so it is left in `legacy` while P moves.
- Post a.cpp (`acme::P<int>{}.v + legacy::w()`): "no template named 'P'; did you mean 'acme::P'" and "class template specialization of 'P' not in a namespace enclosing 'acme'".
- A plain class body split the same way fails closed (MoverUnknown or UnitUnknown).

**Fix for WG1 and WG2:** treat any declaration under `--from` whose extent spans inclusions (namespace, linkage block, class, specialisation) as "foreign": give it a barrier and record its units at its home span, or fail closed. Never drop it silently at `members.rs:372` or `:492`.

**WG3 (must-fix): the implementer's open point is wrong.**
- Tree:
  - `x.h` = `#ifdef O\nnamespace other {\n#endif\nnamespace legacy {\nstruct Y { int v; };\n}\n#ifdef O\n}\n#endif`
  - `a.cpp` = `#include "x.h"\nint f(legacy::Y &y) { return y.v; }` plus its own `namespace legacy { struct Mine {}; } legacy::Mine gm;`
  - `b.cpp` (built with `-DO`) = `#include "x.h"\nint g(other::legacy::Y &y) { return y.v; }`
- No policy.
- Plan: x.h is AllMovers, renamed to `namespace acme {` in both readings.
- Pre: both TUs compile. Post a.cpp compiles. Post b.cpp: "no member named 'legacy' in namespace 'other'". Confirmed by hand.
- Also wrong:
  - with an S2 stayer;
  - with a policy stayer;
  - when the enclosing namespace is opened by a macro (`OTHER_BEGIN`);
  - with one TU including x.h twice.
- Correct: `O` opening a namespace itself named `legacy`, and the control with the conditional `other` in the includer (MF2).
- Cause: `members.rs:114` records a view only when the enclosing namespace is in another file (`enclosing_namespace_in_other_file`, `:744`). TU b's `other::legacy` reading is never recorded.
- Fix: record a view for every opening in an owned file that is not under `--from` but whose path contains the from-root name, wherever its enclosing namespace is written.

**WG4 (should-fix, a regression from FR6): hard error on linkage specifications inside the root.**
- What fails: `FoldError::MoverUnknown` (`fold.rs:975`) stops the whole run with `fold: unit_unknown: owned moving unit …` for any owned mover inside a linkage specification under `legacy`. This covers braced `extern "C++" {…}` and `extern "C" {…}` blocks with only movers, and the unbraced `extern "C++" inline int cf() {…}`. All five of my linkage probes fail this way on head.
- Before FR6 (with N3 applied):
  - movers-only blocks and unbraced definitions moved correctly;
  - a mover in a block with a stayer outside it (`zzg_r5_braced_cxx_stay_z`) was a latent wrong answer ("use of undeclared identifier 'acme'").
  
  So the check closes a hidden wrong answer, but refuses the common movers-only case.
- Cause:
  - A single-file linkage block becomes an Unrecognised barrier, and its units are never recorded (members.rs Pass 3a).
  - Pass 3b skips the block (`:439`).
- How common: rare in llvm (8 hits in 5 files, 1 braced: `PassPlugin.h`) and in libc++ (3 hits, 1 braced: `exception_ptr.h`). Common in libc++abi: 20 hits in 14 files, 13 braced, in `namespace __cxxabiv1` (`cxa_exception_storage.cpp`, `cxa_guard.cpp`, `cxa_personality.cpp`, …). Clang has none.
- Fix: record the units of a linkage block as members, either at the block's span or at their own spans with the block as a barrier.

## Must-fix
- **MF-G1 (WG1).** `members.rs:372` and `:492` drop a member whose extent spans files; `:439` lets its inner units be recorded at their own spans. Extend the "foreign" handling at `:122` to linkage blocks (and class or specialisation bodies), or fail closed.
- **MF-G2 (WG3).** `members.rs:114`: a view inside a same-file enclosing namespace that is not under `--from` is never recorded.

## Should-fix
- **SF-G1 (WG4).** Linkage specifications inside the root are a hard error (`fold.rs:966–981`, caused by `members.rs` 3a/3b). This affects libc++abi.
- **SF-G2 (WG2, and the exemption, `fold.rs:970`).** The kind-based exemption also exempts a real namespace-scope specialisation that the extract dropped. Proposed narrower rule:
  - On the extract side, per TU: every owned entity that is its own namespace-scope unit (`namespace_scope_unit(ast, keys, d) == keys.entity(d)`) and is written in an owned file must be recorded in this TU's members or in `outside`; otherwise fail with `unit_unknown`.
  - This covers every kind, so the fold exemption can go.
  - Alternative: an `is_unit` bit on the ownership entry (`ownership.rs` already calls `namespace_scope_unit`).
- **SF-G3 (test gaps that let mutants survive).**
  - R1 (the foreign check looks at the body only) survives every non-zz test, but my probe `zzg_r6_kw_nested_stay_q` gives a wrong answer under it. The tree is `kw.h` = `namespace detail\n`, with the braces in x.h inside `legacy`. Post x.h does not compile ("expected '{'"). Head gives the correct answer. Add this shape as a test.
  - R4 survives because `fold_mff1_mover_unknown_fails_closed` (`slip_reduce/tests/fold.rs:3334`) only uses a Class ghost. Add a Function or Variable ghost.

## Notes
- **N-G1.** `members.rs:472` cites "spec/migrate.md §4.3", but the rule is in §2.2 kind 3. The message ("opened by one included file and closed by another") is also wrong when only the `namespace legacy` keyword is in a header (`zzg_r6_kw_root`); that case still fails closed.
- **N-G2.** Begin/end macros used in one file (the `_LIBCPP_BEGIN_NAMESPACE_STD` form) are not foreign. A Mixed block whose run boundaries fall inside a macro expansion refuses `macro_body` and keeps the whole file. Conservative, and not new.
- **N-G3.** `zzf_e_inline_macro_ns` fails exactly as in re-check f. This is a harness artifact: it spells the display name `legacy::Y`, which is ambiguous. x.h stays whole.
- **N-G4.** `zzf_wf1_root_by_headers_*` now fail in `Fixture::build`, because the extract fails closed. That is intended, and `render_mff1_root_by_headers_fails_closed` covers it.

## Status of re-check f's items
| Item | Status |
|---|---|
| MF-F1 / WF1 | Closed for namespaces, but not as a class: WG1 (linkage blocks) and WG2 (specialisation bodies) are the same class. |
| SF-F1 | Closed: the union is sound (Q4). |
| SF-F2 | Closed: H1 and H6 are killed; H2 is equivalent (Q6). |
| SF-F3 | Closed: the per-round assertion is in place and E2 is killed by 22 render tests. |

## Answers to Q1–Q8
**Q1.** Not closed as a class.
- **Re-check f's probes:** 53 correct; all three WF1-unconditional policies, all three `q1f` open/close-conditional cases and all three inner-header cases are correct.
- **Each new shape, correct or failing closed:**
  - three files (`open.h` opens `legacy {`, `mid.h` opens `detail {`, `close.h` closes both);
  - a close in a header with the open in the main file;
  - an opening spread through a `.inc` file in the middle of a body;
  - an open header under `#if` in one TU only;
  - BEGIN and END macros defined in different headers;
  - a foreign opening at file scope next to a normal opening (a root written by headers fails closed in the extract);
  - nested foreign namespaces;
  - the inner header holding the whole pair;
  - files with no trailing newline.
- **Linkage blocks spanning files:** wrong when a stayer is inside the block (WG1).
- **Compilation:** every pre and post image went through clang++-19 `-std=c++20 -fsyntax-only` in the harness (136 verdicts); about 20 were also compiled by hand, including WG1 and WG3.

**Q2.**
- **The shared span:** the fold never moves or wraps part of it. Any `ForeignOpening` barrier in a subtree flags its root, so the subtree is kept whole. I tested a forward declaration sharing the span and the namespace reopened elsewhere; both were correct.
- **The exemption:** these were all correct:
  - `template<> void legacy::f<int>()` at file scope (no policy, stay f, stay Y);
  - a partial specialisation in `other.h`, and a qualified one at file scope;
  - a deduction guide in `a.cpp`.
  
  But the exemption also hides WG2.
- **A narrower rule:** yes, see SF-G2.

**Q3.** The header pair is essentially absent from LLVM and libc++. A scan of 57,762 headers and `.inc`/`.def` files found only false positives (pragma pack, scudo wrappers, Unix `Path.inc`, test inputs) and no real open/close header pairs. The macro used inside one file dominates: `_LIBCPP_BEGIN_NAMESPACE_STD` in 895 libc++ headers, `LIBC_NAMESPACE_DECL` in 2,257 libc files; `ABSL_NAMESPACE_BEGIN` is the same form. So the cost of the conservative rule is negligible there. For the migration's own codebase it is unknown; its owners should grep for header pairs.

**Q4.** The union cannot cover a stayer that neither bound covered, and it cannot cross a file.
- It only matters inside a root that is already flagged and kept whole when it has a stayer.
- A close in another file makes the opening foreign before the union is taken.
- Re-run: the three-TU shape (no policy, stay w, stay y, stay v2/z). My variants: the root's close placed by configuration (`detail` at file scope in one reading, `legacy::detail` in another), a close in a header in one reading only, and a `{` placed by configuration. All correct and compiling.
- R5 (no union) is killed.

**Q5.** Wrong; see WG3 for the minimal reproduction. Must-fix.

**Q6.** The argument holds.
- When two blocks share an identical span, check 2's innermost-container walk always finds a container and flags both roots, so check 1 adds nothing.
- Improper nesting comes only from conflicting bounds, which now flag the root.
- H2 survives every test, and all 136 of my probe verdicts are unchanged under it, including `zzg_q6_overlap`. Equivalent.

**Q7.** See the table below. Findings:
- R1 survives the suite but is killed by my probe (SF-G3).
- R4 survives the suite (SF-G3).
- R2 is effectively equivalent. Its one gap is a `{` alone in a header while the `namespace` keyword and the `}` share a file. That is contrived, and I did not probe it.
- G2 and G3 survive as before (conservative and equivalent respectively), with unchanged verdicts on my probes.

**Q8.** All green on head:
| Suite | Result |
|---|---|
| `slip_reduce --test fold` | 41 passed |
| `slip_refactor --test relocate_fold` | 36 passed, 1 ignored |
| `slip_refactor --test relocate_render` | 41 passed |
| `slip_model --test migrate` | 6 passed |
| `slip_cli --test pitfalls` | 21 passed |
| `slip_digest --lib` | 367 passed, 4 ignored |

The flaky `counterfactual_oracle_*` test did not fail.

## Mutation table
All 37 mutants applied cleanly and were reverted with `git checkout -- <file>`.
| Mutant | Result (killing tests) |
|---|---|
| F1 dedup inclusions | killed (14 render tests) |
| F2 drop views outside from | killed (`render_mf2_views_outside_from` and 3 more) |
| F3 drop tie | killed (`render_wb4_friend_redeclared_declared_only`) |
| F4 drop outside status | killed (`render_mf3_outside_opening`, `render_sfe2_*`) |
| F5 drop one-text guard | killed (`fold_fr4_one_text_stayer_and_mover_refuses`) |
| F6 S7 reason echo | killed (`fold_wa4_s7_bidirectional_iff_propagation`) |
| F7 keep blocks never under from | killed (`fold_fr4_view_outside_from`) |
| F8 friend template unmapped | killed (`render_wb4_variants`) |
| F9 views merged by offset | killed (`render_mf1_wb1_file_scope_and_nested_views`) |
| G1 merge drops later inclusion members | killed (3 render tests) |
| G2 merge drops skipped group | survived (known: conservative; my probes unchanged) |
| G3 tie does not map template pattern | survived (known: equivalent) |
| G4 outside only explicit instantiation | killed (`render_mf3_outside_opening`, `render_sfe2_*`) |
| G5 outside tie extension dropped | killed (`render_sfe2_friend_in_outside_specialisation`) |
| G6 block needs every view under from | killed (3 fold tests) |
| G7 tie functions only | killed |
| E1 cross-block check removed | killed (`fold_fr5_mfe1_*` ×2) |
| E2 block refused not set along chain | killed (22 render tests) |
| E3 SFE1 no-mover rule removed | killed (2 fold tests) |
| E4 SFE3 check removed | killed (`fold_fr5_sfe3_tie_split_fails_closed`) |
| H1 check 2 only when member stays | killed (`render_sff2_*` ×2) |
| H2 span check needs all readings to stay | survived; equivalent (Q6) |
| H3 SFE1 not for included views | killed (2 fold tests) |
| H4 tie check one direction | killed (`fold_fr5_sfe3_tie_split_fails_closed`) |
| H5 keep whole root only | killed (`fold_fr5_mfe1_nesting_split_refuses_at_root_and_converges`) |
| H6 innermost with no ancestor walk | killed (`render_sff2_walk_ancestors`) |
| N1 foreign barrier not set | killed (10 `render_mff1_*` tests) |
| N2 foreign units as direct members | killed (`render_mff1_root_by_headers_fails_closed`, `render_mff1_variants_open_holds_decl`) |
| N3 mover check off | killed (`fold_mff1_mover_unknown_fails_closed`) |
| N4 conflicting bounds a hard error | killed (`fold_rejects_bad_shards_and_blobs`, `fold_sff1_*`) |
| N5 extract root-by-headers check off | killed (`render_mff1_root_by_headers_fails_closed`) |
| R1 (mine) foreign check on body only | **survived the suite**; my probe gives a wrong answer (SF-G3) |
| R2 (mine) foreign check on extent only | survived; effectively equivalent |
| R3 (mine) no barrier inside foreign | killed (`render_mff1_root_by_headers_fails_closed`) |
| R4 (mine) exemption widened to all but Class | **survived the suite** (SF-G3); one probe verdict changed (`zzg_r5_unbraced_cxx_fn_def` goes from failing closed to correct) |
| R5 (mine) first-seen bounds, no union | killed (`fold_sff1_conflicting_bounds_split_at_root`) |
| R6 (mine) flag root only for a barrier on the root itself | killed (`fold_mff1_foreign_opening_refuses_root`) |

## Kiln findings
None. Every image was checked with clang++-19, and the front end parsed every probe consistently.