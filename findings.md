# WP-174 fix round 4 re-check (review e)

I couldn't write the findings file (subagents may not write report files), so here is the whole document.

**Unit:** `98552710` on `wp/174-fr3` (FR4 `b3847226` plus the clippy fix), worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d`.

## Verdict: do not merge yet

FR4 closes re-check d's WA-2, WA-3, SF-1 to SF-4, N-1 and N-2. It also fixes WA-1 for the shape d reported.

MF-1's fix creates a new failure, WA-1 below. The fix sorts every merged run into claim order (`items.sort_by_key(|it| it.node)` in `merge_runs`). When copies place the source out of file order, insertions from different copies that meet are now reordered across their anchors. Examples are an exchange of two ranges, or the same range copied twice. clang then reads the code differently. FR3's emission order got these shapes right.

A second, older class is also open. `settle`'s line breaks don't know what surrounds the run in the post-image. A copy that carries an insertion into a `#define` line, a `//` comment or a string literal of the post-image breaks it.

No producer makes either shape today, and verify would catch most cases. They are still wrong answers under the brief's definition.

## Wrong answers

### WA-1. Runs that meet after out-of-order copies are reordered by MF-1's sort

This is new in FR4.

**Exchange.** Pre-image `int v = M -;\n`.
- Replace `[8,11)` by `[copy(10,11), " ", copy(8,9)]`, which gives `- M`.
- Insertion `before` at 8, bound to `M` (8..9): `#define M 1`.
- Insertion `after` at 11, bound to `-` (10..11): `#undef M`.

| | Output | clang |
|---|---|---|
| FR4 | `int v = -\n#define M 1\n#undef M\n M;\n` | `-std=c++20 -fsyntax-only`: `error: use of undeclared identifier 'M'` |
| Expected (each copy as the root writes it; also what mutant F1, emission order, gives) | `int v = -\n#undef M\n#define M 1\n M;\n` | accepted; `-E` gives `int v = - 1;` |

Related probes:
- With no space between the two copies (`xchg-adjacent`), the result is the same.
- With plain insertion texts (`xchg-order`), `int after_minus;` no longer comes directly after `-`. Each copy alone (`xchg-ref-minus`, `xchg-ref-M`) puts its insertion next to its anchor.

**Duplicate.** Pre-image `int x = G 0;\nint y = Z 0;\n`.
- Replace `Z` by `[copy(G), " ", copy(G)]`.
- Insertion `before G` at 8: `#define G 1 +`.
- Insertion `after G` at 9: `#undef G`.

| | Output in `y` | clang |
|---|---|---|
| FR4 | `… G\n#define G 1 +\n#undef G\n G …` | `use of undeclared identifier 'G'` |
| Emission order | gives `1 + 1 + 0` | accepted |

**Why it happens.**
- `merge_runs` orders every insertion of the two runs by node, which is the claims' `(at, side, rank)`.
- That order is right only for insertions from the same source gap: the white space between two adjacent tokens, which copies split, as in d's WA-1.
- For insertions from different gaps, which a copy layout brings together, the right order is emission order.

**Suggested fix.**
- Sort by claim only within one `(file, source gap)`, and keep emission order between gaps. Alternatively, refuse when the sort would move an insertion across one from a different gap.
- That also makes the "two files meet" refusal unnecessary, since different files are always different gaps.
- Add both repros as tests, and add exchange and duplicate shapes to the differential.

### WA-2. A copy carries an insertion into a directive, a `//` comment or a string of the post-image

This class predates FR4; neither §4.2 nor N-2 covers it. The source checks look only at the insertion's own file around `at`. The N-2 check looks at what follows a run, not at the line the run lands in. All four cases below are accepted.

**`ctx-dir-before`.**
- Input: pre-image `int x = 1;\n#define M int y = 2;\nnamespace n { M }\n`. Replace `int y = 2;` by `copy([0,10))`. Insertion `before int` at 0: `static_assert(1);`.
- Output: `…\n#define M\nstatic_assert(1);\n int x = 1;\nnamespace n { M }\n`.
- Effect: `M` is now empty and the copied code lands at file scope. clang: `redefinition of 'x'`.

**`ctx-dir-after`.**
- Input: the same, with insertion `after ;` at 10: `int q = 0;`.
- Output: `#define M int x = 1;\nint q = 0;\n`.
- Effect: the insertion escapes `M`'s body. clang: `redefinition of 'q'`.

**`ctx-line-comment`.**
- Input: `int y = 2;` replaced by `[lit("int y = 2; // was: "), copy([0,10))]`, a "comment out" transform.
- Output: `int y = 2; // was:\nstatic_assert(1);\n int x = 1;\n`.
- Effect: the commented-out copy becomes code. clang: `redefinition of 'x'`.

**`ctx-string`.**
- Input: `"old"` replaced by `[lit("\""), copy([0,10)), lit("\"")]`.
- Effect: the line breaks cut the string. clang: `expected expression`.

**Suggested fix.** `settle` already sees the whole post-image. Lex the post-image line holding the run, under both trigraph readings. If the run follows code on that line, refuse it when its position is inside a directive, a `//` or block comment, or a literal.

## Must-fix
- **MF-1:** WA-1, the regression from MF-1's sort.
- **MF-2:** WA-2. Either refuse it, or narrow §7.1's "byte-identical … no shape is an exception" claim and say what it doesn't cover.

## Should-fix

### SF-1. Bound-token ranges that aren't whole tokens are accepted (Q3)

- **How they reach apply:** through any shard or edit set. Validation checks only `lo < hi <= size` and the side rule, and reduce passes the range through.
- **What apply does:** it splits multi-character punctuators silently:
  - `8 >> 1` with `after` the first `>` gives `8 >\n…\n> 1`;
  - the same happens with `<=`, `<=>`, `->*`, `...` and the digraph `<%`;
  - a cut after the `\` of a UCN (`caf\` + newline) makes a line splice;
  - clang errors on each.
- **Kiln's own splits are safe:**
  - Kiln splits `>>`, `>=` and `>>=` after a template close into two tokens (`a_split_greater_greater_is_two_tokens`).
  - An insertion at that split (`A<A<int>\n…\n> x;`) reads the same, and clang accepts it.
- **Spec and code disagree:** §4.2 now says neither end of the gap lies "inside a token", but `scan` emits punctuators as single bytes, so it can't check that.
- **Suggestion:** lex punctuators maximally and refuse a bound-token edge inside one, except the `>` splits. Otherwise, state the precondition in §4.2 and have apply rely on it.

### SF-2. Mutant survivors that aren't equivalent

Each needs a test whose name doesn't start with `zz`. The repros are in `zz_review174e_apply.rs` (`zze_survivors`, `zze_line_starts`).

- **E3, a comment opener not read through a splice.**
  - Shape: `#define IGN(...) 0\nint v = IGN(a /\\\n* c */ # b);\n` with an insertion `after a`.
  - Base refuses it (N-2). The mutant accepts it, and clang gives `invalid preprocessing directive`.
- **E5, the N-2 check also run at line starts.** It refuses three shapes the base accepts, and no test notices:
  - an insertion `before` a directive's `#` at a line start (`int a;\n#define G 1…`);
  - `after ;` with `at` at the start of the next line, before `#define`;
  - the same, before `#include`.

  A line inserted before a directive line is common, so this over-refusal would hit real refactorings.
- **E6, `next_token` stopping at a block comment.**
  - Shape: `IGN(a /* c */ # b)` with an `after a` run, or `before #` at the comment.
  - Base refuses it. The mutant accepts it, and clang gives `invalid preprocessing directive`.

### SF-3. `insert_at_directive_refused` control 4 lost its raw-string half (Q4)

- Neither new insertion's gap contains the raw string `R"(\n#define ALSO_NOT\n)"`. A scanner that took that `#define` for a directive would still pass.
- Suggestion: add an `after` insertion bound to the raw-string token, with spaces after it. A scanner that misreads the raw string gets out of step at `)"` and sees the gap as inside a string.

## Notes
- **N-1. The handback miscounts the clamp refusals.** It says 2,056 copies were refused under the clamp rule; its own `diff.log` and my run both give 1,992. By shape:

  | Shape | Refused |
  |---|---|
  | include1 | 64 |
  | include2 | 54 |
  | single | 335 |
  | nest2 | 253 |
  | nest3 | 350 |
  | split | 320 |
  | split-full | 38 |
  | split-in-outer | 318 |
  | two | 260 |
- **N-2. E1 survives, but only changes formatting.** E1 merges runs across a splice or a line ending.
  - Root and copies change together, and tokens are identical. Only the line the splice falls on moves: `\\\n\n` before the second insertion becomes `\\\n` after the run.
  - No test pins the root's bytes for two runs separated by a splice.
- **N-3. The wider directive reading over-refuses a little.** All cases fail closed and are either backed by the standard or harmless:
  - `return\nmodule;` is refused. clang 19 reads it as code, but [cpp.pre] (P1857) makes `module ;` at a line start a directive.
  - `int a; /* x\n */ #define` is taken as a directive; clang doesn't take it as one.
  - `export` followed by any `import` or `module` counts as a directive.
- **N-4. Insertions bound to the arguments of a pasting macro paste into the inserted text.** `CAT(x,\n+ 0 +\n y)` gives `pasting formed 'x+'`. Marking that tier 1 is the producer's job; apply can't know it.

## Re-check d's items

| Item | Status |
|---|---|
| WA-1 (crossed sides across a copy edge) | Closed for in-order copies: d's repro and every wrap are identical, and the differential finds 0 differences. The class isn't closed: copies out of order now fail the other way (new WA-1). |
| WA-2 (copy edge in a comment) | Closed. The clamp rule refuses it (h1, h2, h2b). |
| WA-3 (tokens between the offset and the bound token) | Closed. Refused at the root and through copies (h3). |
| SF-1 (`??=`) | Closed. `??=`, `%:`, `%` + splice + `:` and `%:%:` are refused at the root and through a copy. |
| SF-2 (trailing white space) | Closed. TRAIL and TRAILB are byte-identical to the root. TRAILB through `[9,15)` is refused because it clamps across a line ending. |
| SF-3 (D5) | Closed. `directive_found_only_with_trigraphs_off` kills F18. |
| SF-4 (`zz` test names) | Closed per the handback's run: B3 and B7 are killed by non-`zz` tests. I didn't re-run `mut3d`. |
| N-1 (stale docs) | Closed (`landings.rs:88-91`, `spec/landed/edits/WP-174.md`). |
| N-2 (runs that start a directive line) | Closed: refused. All my line-start probes give the right result (Q1). |
| N-3 (memory) | Unchanged. |

## Answers

### Q1. Are the classes closed?

**Meeting runs.**
- **Across a line splice, `/**/` or ` /**/ `:** the runs aren't merged. The root and six copy layouts are byte-identical, and clang accepts each. The layouts cover each side, both sides, an outer copy, and copy edges inside the gap.
- **A copy edge shared by copies of two files:** refused when only `[ \t]` lies between; accepted with a `\n` between.
- **`before` and `after` at one `at` with equal ranks:** `after` comes first (`Side::After = 0`). FR4's `pair-equal` test and the differential cover it.
- **Rank ties:** they can't happen. Validation requires insertions sorted by `(file, at, side, rank)` with no two equal, so node order is claim order.
- **What remains open:** WA-1.

**The §4.2 gap rule.**
- **Multi-character punctuators:** these can be cut only by a bound-token range that isn't a whole token (SF-1).
- **Offset inside a raw string's delimiter:** refused.
- **Offset inside a UCN identifier:** refused ("token lies between" or "inside").
- **Offset inside a UTF-8 identifier:** refused.
- **Offset inside a header name, in `#include` or `__has_include`:** refused as a directive.
- **A token made by `##`:** it has no file range of its own. Binding to an argument pastes into the insertion (N-4).

**Directive and module line starts.**
- **Refused:**
  - `export \` + newline + `import x;`;
  - `return\nmodule;` (the standard's reading);
  - `/* c */ # b` after a run, also with a multi-line comment.
- **Accepted:**
  - `int module;`, `module = 1` and `module.x`;
  - `export int f();` and `export {`;
  - `_Pragma("message(\"# x\")")`;
  - `"%:x"`;
  - `int\nimport;` and `import\n, x`.
- **clang:** it agrees wherever my test inputs were valid C++. The remaining errors came from the inputs themselves: `export` outside a module, or `module` at the start of a file-scope declaration. Those error the same way in the pre-image.

### Q2. A header's copied insertion meeting the includer's insertion

- **Is refusal right?** Yes, as a fail-closed default.
- **How often it arises in the migration: 0 times.**
  - 09 §15.3's two insertions are the `reopen` wrap halves (M3/M4, ranks 0 and 1) and U1's paired directive (rank 2).
  - Each is claimed in the file whose bytes it binds to, and the wrap's reopened header is a copy of the same file's opening (§5.1).
  - No M4 edit is a cross-file copy, so a header's insertion never enters an includer's post-image.
  - In the brief's example, `namespace acme {` at the top of a header and `using` lines in an includer are in two different post-images and never meet.
  - My `twofiles-header-includer` probe, a cross-file copy with a newline between the runs, is accepted.
- **Better than refusal:** with WA-1's fix (emission order between gaps), runs from two files would come out in the right order, and the refusal could be dropped.

### Q3. Can a bound-token range that isn't a whole token reach apply?

- **Reach:** yes, through a shard or edit set. No producer makes one today, and Kiln itself makes such ranges only for its safe `>` splits.
- **Effect:** ranges ending inside `>>`, `<=`, `<=>`, `->*`, `...` or `<%` are accepted and split the punctuator, and clang errors on each.
- **Rating:** I rate it a should-fix, not a wrong answer, because such a claim already breaks §4.2's "bound token" precondition. It becomes a wrong answer the day a producer computes token ranges by arithmetic.

### Q4. The four changed expectations

All four are fixes, not tests bent to pass:
- **`adv_line_splice_chains…` case 4:** `foo` follows `// comment \\` + newline, so it is comment text, and clang agrees. FR3 uncommented it, a real wrong answer; it is now refused.
- **`fr3_trigraph_splice`:** the same wrong answer, under trigraphs.
- **`inner_copy_of_unrelated_edit…`:** the generator now makes `after` gaps over spaces only. That keeps its inputs valid; it doesn't hide a failure.
- **`insert_at_directive_refused`:** it had to change, but its raw-string half no longer tests anything (SF-3).

The `int g = 1;  \n` white-space change:
- It is byte-identical between root and copy (`fr4_trailing_white_space_matches_root`, TRAIL and TRAILB).
- §7.1 describes it. The `[ \t]*` before a run moves after it, and the run's last line ending is left out when the byte after the `[ \t]*` is a line ending.

### Q5. Mutants

The full results are in the mutation table below. On the two mutants the implementer called equivalent:

**F7 is equivalent, but the reasoning has a hole.**
- The reasoning misses one case: an element can end inside an all-blank clamp gap. That happens on the `after` side, when a line comment ends in trailing blanks and the copy edge falls in them (`int a; // c  \nint b;`, with copy `[0,12)` or `[0,11)`).
- Under F7 those copies are accepted and are byte-identical to the root, because `settle` moves the blanks after the run. So F7 is still equivalent.
- The real code refuses that shape. That over-refusal is harmless, since copy ranges are token extents.

**C2'' is equivalent.**
- When `after_code && ends_line && splice_open`, `close_splices` writes the same line endings: 2 for `\` or `\\\r`, 1 after `\\\n`.
- The N-2 branch needs `!ends_line`, so it isn't affected.

### Q6. Regressions

All green:

| Target | Tests passed |
|---|---|
| `slip_apply --lib` | 6 |
| `slip_apply --test insertions` | 49 |
| `slip_model --lib` | 9 |
| `slip_model --test insertions` | 7 |
| `slip_reduce --test insertions` | 16 |
| `slip_cli --test insertions` | 4 |

## Differential counts

`zz_review174d_apply.rs`, 3,000 cases, d's seed.

**Roots:** 2,990 built and 10 refused (9 for a directive in the gap, 1 under N-2).

**Copy images:** 64,157 built, every one byte-identical to its root, with 0 problems.

| Shape | Byte-identical copy images |
|---|---|
| single | 16,748 |
| split | 7,994 |
| split-full | 2,826 |
| split-in-outer | 7,980 |
| two | 7,535 |
| nest2 | 7,945 |
| nest3 | 7,479 |
| include1 | 2,926 |
| include2 | 2,724 |

**Refused copies:** 1,992 under the clamp rule and 2,987 as "not effective".

**Token comparison** (`tokcmp.py`, `tokdiff.py`): 2,991 cases, 0 copy images that differ, 0 token mismatches.

**Hand shapes:**

| Shape | Result |
|---|---|
| CROSS | 5 of 5 identical |
| h1, h2, h2b (comment cuts) | refused |
| h3 (`x + y`) | refused at the root |
| h6 (`IGN(a # b)`), h7 (inside `import`) | refused |
| h8 (splices) | root and copy identical |

**Gaps:** the generator never makes exchanges, duplicated ranges, or copies into a directive, comment or literal. That is why it missed WA-1 and WA-2.

## Mutation table

Each mutant was applied alone, run against `slip_apply --lib` and `--test insertions`, and reverted with `git checkout`.

| Mutant | Killed by (non-`zz` tests) |
|---|---|
| F1 merge unsorted | `fr4_clamp_gaps…`, `fr4_crossed_sides…`, `fr4_include_copies…`, `fr4_runs_meeting…` |
| F2 merge only adjacent | 7 tests, including `fr3_copy_keeps_root_order…` and `insert_rank_order` |
| F3 emit never merges | 10 tests |
| F4 cross-file check off | `fr4_include_copies_keep_order_and_two_files_refuse` |
| F5 clamp check off | `fr4_clamp_gaps_and_insertion_gaps_refused` |
| F6 clamp blank check off | `fr4_clamp_gaps…` |
| F7 clamp element check off | **survives:** equivalent (Q5) |
| F8 gap token check off | `fr4_clamp_gaps…` |
| F9 gap across check off | `adv_line_splice_chains…`, `fr3_trigraph_splice`, `fr4_clamp_gaps…` |
| F10 no `??=` | `fr4_directive_spellings_refused`, `fr4_text_after_a_run…` |
| F11 no `%:` | the same two |
| F12 N-2 check off | `fr4_text_after_a_run…` |
| F13 no import lines | `fr4_text_after_a_run…` |
| F14 no module lines | `fr4_text_after_a_run…` |
| F15 no export lines | `fr4_text_after_a_run…` |
| F16 N-2 trigraph reading off | `fr4_text_after_a_run…` |
| F17 `ends_line` doesn't skip blanks | `fr4_trailing_white_space_matches_root` |
| F18 (port of D5) | `directive_found_only_with_trigraphs_off`, `fr4_directive_spellings_refused` |
| F19 (port of D7) | `fr3_run_at_the_end_of_an_insertion…`, `fr3_runs_meeting_before_a_line_ending…` |
| C1'' between items | `adv_line_splice_chains…`, `fr3_spaced_splice_is_a_splice` |
| C5'' before a run | 11 tests |
| C1'' (SF-C) | `fr3_splice_after_last_insertion_is_closed` |
| C2'' | **survives:** equivalent (Q5) |
| R2'' | `fr3_run_at_the_end_of_an_insertion…` |
| B2'' | `fr3_directive_continuations_refused` |
| T2'' | `fr3_directive_continuations_refused`, `fr3_trigraph_splice`, `fr4_directive_spellings_refused` |
| D1 | many `adv_*` and `fr3_*` tests |
| D2 | many tests |
| D3 | many tests, including `fr4_clamp_gaps…` |
| D4 | lib test `splice_open_matches_clang_and_kiln_readers` |
| D5, D7 | don't apply because the code was rewritten; ported as F18 and F19, both killed |
| D6 | many tests |
| D8 | `fr3_spelled_white_space_before_a_run_stays`, `inner_copy_of_unrelated_edit…` |
| **E1** merge across a splice or line ending | **survives:** formatting only (N-2) |
| **E2** gap end inside a comment passes | `adv_line_splice_chains…`, `fr3_trigraph_splice`, `fr4_clamp_gaps…` |
| **E3** comment opener not read through a splice | **survives:** not equivalent (SF-2) |
| **E4** `module` always a directive | `fr4_text_after_a_run…` |
| **E5** N-2 check at line starts too | **survives:** not equivalent, over-refusal (SF-2) |
| **E6** `next_token` stops at a block comment | **survives:** not equivalent, wrong answer (SF-2) |

## Kiln findings

None. Kiln's split `>>` tokens behave as expected, and an insertion at a split reads the same.

## Housekeeping and files

**Clean state:**
- `git status --short` in `rev-174d` is empty, and every mutant was reverted.
- The probes `zz_review174d_apply.rs` and `zz_review174e_apply.rs` were deleted from the tree.
- `/build/slip-helper/zz-174e` is removed.

Files are in `/Volumes/AgentWork/slip-helper/.build/review-174/e/`:
- `zz_review174e_apply.rs`: repros for WA-1, WA-2, SF-1 and the survivors
- `mut8e.py`: mutants E1–E6
- `mut5.py`, `mut6.py`, `mut7.py`: copies with the worktree path fixed
- `run-reg.sh`, `run-diff.sh`, `run-probe.sh`, `run-muts.sh`
- `logs/`: regression, differential, token comparison, probe and survivor logs
- `muts/muts.status`
- `clang-out/`: every probe image, plus `xchg-expected.cc` and `dup-expected.cc`, which clang accepts