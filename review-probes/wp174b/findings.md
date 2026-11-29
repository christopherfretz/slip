The fix round holds up. W1 is closed, every spelled or keyed-identifier piece still gets exactly one obligation at its exact post-image range, and S1 is closed for both of its cases. I found no lost insertion and no missing or wrong obligation. There is one must-fix, and it comes from merging main (WP-154) into this branch, not from the fix itself. Writing `/Volumes/AgentWork/slip-helper/.build/review-174/b/findings.md` was refused, so the full text is here.

## WP-174 FR1 re-check (PR #26, head 587c93c6, worktree rev-174b)

### First-review items

| Item | Status | Evidence |
|---|---|---|
| W1 | **closed** | The exact case gives 1 INS without X and 2 with X, each with an exact obligation. All 15 neighbourhood probes give the expected count. 16,950 generated sets agree with two oracles. The mutant that reverts the fix is killed by the PR test and by my probes. |
| S1 | **closed** for `return foo;` → `"return\ng\n foo;\n"` and `x = foo;` → `"x = \ng;\nfoo;\n"` | Line start is judged at splice time from the enclosing buffer. While that buffer is itself an expansion starting at offset 0, the decision is passed up through `leading_insert_eol`. That is equivalent to judging from the post-image byte before the expansion. CRLF gives `"x = \r\ng;\r\nfoo;\r\n"`, a file's first byte gives `"g;\nfoo;\n"`, and after `/* c */` it gives `"/* c */ \ng;\n"`. SF1 and SF2 remain. |
| S2 | **closed**, with gaps (SF3) | D4, X1, X5, X2, D5 and D6 are now killed. The tests for order independence, mixed groups and cyclic sets exist. The copy case of `insert_spelled_obligation_ranges` is strengthened. The CLI unseen test runs parse, reduce and check with a real verify worker. |
| S3 | **closed** | Guards for non-empty subjects, `observers >= 1` and `votes >= observers` are in. Per-field tests now cover InsertEdit (file, side/rank in binary and JSON, macro, first), InsertRefusal (file, at, display, sort, first), the kept/unresolved sort, groups disjoint from `set.groups`, and a SHRD member in two groups. S3a, S3b and S3c are killed. |
| Counters and POST_MAX | **closed** | `reduce.sites*` now count insertion sites (N1 killed). POST_MAX is checked before allocating, in `copy_length` (+1 per insertion) and incrementally in `push_bytes`. N2 is killed only by the library unit test. |

### Findings

**wrong-answer:** none found.

**must-fix**
- **MF1. Dependent landings ignore insertions.**
  - **Where:** `crates/slip_model/src/landings.rs` `collect_landings` (the debug assert at :281 on the fast path, :594 on the copy path) and `dependent_landings` (:839). It is reached through `crates/slip_reduce/src/declared.rs:93-96`, which `slip check` calls (`crates/slip_cli/src/transform/check.rs:100,541`).
  - **Debug builds panic** as soon as a set has both a dependent piece and any insertion: `post-image landing length matches planned size` (left 23, right 35).
  - **Release builds give wrong `Declared.tokens`.** They return pre-insertion offsets, for example `bar` at 15..18 when the post-image has it at 27..30. verify treats such a token as inert, so a valid set is refused.
  - **A dependent piece inside an insertion gets no token at all.** `has_dependent` scans only `set.edits`, and the walk skips insertion nodes. That breaks WP-154 §5.2's "each time … one landing". Reduce does put dependent pieces into insertions (`set.rs:504`). This stays latent only because no transform emits insertions yet.
  - **Repro:** pre-image `int a;\nint b = foo(x);\n`, with `rep(foo)=Dependent{bar, was foo}` and an insertion before `int` at 0. Probes `zzb_dependent_landings_with_insertions`, `zzb_dependent_landings_copy_path` and `zzb_dependent_piece_in_insertion_has_no_landing` show it.
  - **Fix, one of:**
    - Record dependent landings in `compose.rs` the way `spells` are recorded when a set has insertions.
    - Fail closed for now: `layout`/`declared` return an error when a set has insertions and any `Dependent` piece.

    Either way, include the insertions' own pieces, and amend `spec/edits.md` §6.2 and WP-154 §5.2. With insertions, landings are no longer "a function of the edit set alone", because indentation and line endings come from the file's bytes.

**should-fix**
- **SF1. "Own line" breaks after a backslash-newline.**
  - **Where:** `compose.rs:337-344` (`emit_insertions`) and `:53-60` (`append`). It affects both the root path and the copy path, and predates S1.
  - **What happens:** `x = \\\nfoo;\n` with `g;` before `foo` gives `x = \\\ng;\nfoo;\n`. That parses as `x = g; foo;`. CRLF behaves the same.
  - **Repro:** `zzb_s1_shapes`, the `after-splice-*` cases.
  - **Fix:** refuse in `check_file_directives` when the preceding line ends in a splice, or treat a preceding backslash-EOL as code.
- **SF2. The copy path indents differently from the root path.**
  - **Where:** `compose.rs:57-64`. In `append`'s whitespace-only case the existing whitespace stays in front of the insertion. `emit_insertions` instead moves it after the insertion (`pending_ws`, :342/:373).
  - **What happens:** `  foo;\n` with `g;` before `foo` gives `  g;\n  foo;\n` at the root, but `    g;\nfoo;\n` when the copy is `rep[2,5)=copy(2,5)`. It is formatting only; obligations stay exact.
  - **Repro:** `zzb_s1_shapes`, `indent-ws` against `indent-ws-root`.
  - **Fix:** move the trailing `[ \t]*` the same way in `append`.
- **SF3. Untested conjuncts.** These mutants survive every PR test:
  - **B3** drops `ie.token.hi <= c2.hi` (`landings.rs:778`) and **loses an insertion**. With pre-image `aa bb cc;\nXX;\nYY;\n`, `rep(3,5)=copy(3,4)`, and Y and Z both copying `0..8`, it gives 1 INS where 2 are wanted.
  - **B7** consults only the first carried replace (`:770`) and **duplicates** INS: `x \nINS\n<\nINS\nbb`.
  - **B8** counts `;` as whitespace in `append`'s whitespace-only test (`compose.rs:58`).
  - **N2** is killed only by the library unit test.
  - **Fix:** add my `zzb_inner_copy_conjuncts` test (it kills B3 and B7) and an `append` whitespace case. Make the property generator produce copy ranges that cut tokens and copies that carry several replaces; its token-aligned ranges are why B3 slipped past both of us.

**note**
- **The PR's property test cannot see a W1-class loss.** Its oracle, "text iff exact obligation", is independent of the code but still passes when an insertion and its obligation vanish together, which is exactly W1's failure. W1 is caught only by the exact-repro half of the test. Of the four shapes you asked about, the generator produces copy edges and two copies of the same range. It does not produce copies of copies, multi-token replaced ranges, or gaps between the insertion offset and its token.
- **Spec §7.1 is looser than the code.** "Carries it through an inner copy" read literally would suppress INS in Y's copy for `rep(6,8, copy(3,5))`. The code correctly requires the inner replace to cover the token and its copy to contain the whole token. The spec should say that.
- **Root and copy rules are asymmetric (as specified).** At the root, "carried by any copy" drops the insertion; inside a copy, only an inner copy suppresses it. Wrapping the same shape in a copied outer edit therefore changes the count from 1 to 2. Nothing is lost.
- **Offsets inside a comment or string.** An insertion offset inside a comment or string is silently inert. That is conservative when the insertion has spelled pieces, because the obligation goes unseen. This is unchanged from the first review.

### Question 1: neighbourhood probes (`zzb_w1_exact_and_neighbourhood`)
Every probe matched its expected count, and every obligation was exact:
- **Exact W1:** 1 without X, 2 with X.
- **Copy of a copy** (Z copies `\nXX;`, which carries Y): 2, or 3 with X.
- **Inner copy at depth 2** (`m=[<,copy(3,5)]`, with Y and Z): 3, or 4 with X.
- **Inner copy inside a copied wider edit:** 2.
- **Two edits copying the same range:** 2, or 3 with X.
- **Copier nested in a replaced edit,** carried by an exact-range copy: 1.
- **Copy-edge `before` and `after`:** 2.
- **Copy edge with a gap,** where the offset is clamped: 2.
- **Site in a copy of a replaced range:** 2.

### Oracles (`zzb_generated_travel_counts_and_obligations`)
- **Generation:** 40,000 sets, of which 16,950 built (6,727 with a replace copy) and 8,128 were refused by build. They cover LF and CRLF, up to 4 replaces mixing literal, spelled, keyed-identifier and copy pieces (so nested and chained copies occur), and 1 to 4 insertions with gaps, copies and keyed identifiers.
- **Decision 7:** obligations are exactly the occurrences of each key's text. 0 failures.
- **Oracle B:** a recursive interpreter written from the spec's rules, structurally independent of `layout`. Per-insertion counts all match. 0 failures.
- **Oracle A:** fully independent. For a token no edit touches, the insertion appears once per occurrence of the token's text. 21,533 checks, 0 failures.
- **Own line:** every emission has only `[ \t]` before it on its line. 0 failures.

### Question 2: line endings next to spelled pieces (`zzb_eol_before_inside_after_spelled`)
I tried the line ending landing:
- before a spelled piece;
- between a replace's spelled piece and a copy;
- inside a chain;
- after an insertion that is followed by a spelled piece.

I also tried it propagated twice and with CRLF. Every range was exact, because the line ending is pushed before `shift` is computed (`compose.rs:60-69`). Mutant B4, which takes the shift before the line ending, is killed by the PR tests and by mine.

### Mutation table (one at a time, each reverted with `git checkout`)

| # | Mutant | PR tests | My probes |
|---|---|---|---|
| W1 | `copies.iter()` again (fix reverted) | killed: `zz_inner_copy_of_unrelated_edit_suppresses_travel` | killed |
| S1 | `leading_insert_eol` ignored in `append` | killed: `insert_expansion_after_code_breaks_line` | killed |
| D4 | keyed identifier skipped for insertions | killed: `insert_keyed_identifier_obligation` (not by the CLI tests) | killed |
| X1 | keep ignored at an insertion site | killed: `insert_keep_and_unresolved_at_site` | n/a |
| X5 | an `after` insertion at `m.hi` treated as inside | killed: `insert_after_at_replace_hi_accepted` | n/a |
| X2 | keep/unresolved ranges not blocking | killed: `insert_inside_keep_or_unresolved_contested` | n/a |
| D5 / D6 | conclude / permits look at `set.refusals` only | killed: `wp174_insertion_refusal_reaches_conclude_and_permits` | n/a |
| S3a / S3b / S3c | no subjects, observers or votes guard | killed: `editset_section_2_s3_reader_guards` | n/a |
| N1 | insertion sites not counted | killed: `insert_sites_counted_in_reduce_counters` | n/a |
| N2 | incremental POST_MAX check off | killed only by `compose::tests::post_max_enforced_incrementally_before_allocating_past_limit` (library test) | survives |
| B1 | root drops every insertion whose token is replaced | killed: `insert_after_at_edit_hi` (build refuses the set) | survives (my generator skips refused sets) |
| B2 | an offset equal to a carried replace's `lo` counts as strictly inside | killed | killed |
| B3 | inner copy need not contain `token.hi` | **survives** | killed: `zzb_inner_copy_conjuncts` (1 INS, 2 wanted) |
| B4 | shift taken before the leading line ending | killed | killed |
| B5 | `emit_insertions` never sets `leading_insert_eol` | killed | killed |
| B6 | no propagation at depth 2 | killed | killed |
| B7 | only the first carried replace consulted | **survives** | killed: `zzb_inner_copy_conjuncts` (duplicate) |
| B8 | `;` counted as whitespace in `append` | **survives** | killed (generated, own-line check) |

That covers the first review's survivors and 7 of neon's 14 FR1 mutants; B1 to B8 are mine.

### Question 5: regressions
`cargo test -p slip_apply -p slip_model -p slip_reduce -p slip_verify --no-fail-fast` passed all 803 tests; the only failures were the three MF1 probes in my own test binary. `-p slip_cli --test insertions --test verify` passed 4 and 48. I did not build main, so "same as main" rests on every suite passing here.

### Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-174/b/`:
- `zz_review174b_apply.rs`: the probes. It belongs in `crates/slip_apply/tests/`, and the three `zzb_dependent_*` tests fail by design.
- `mut2.py` and `run-muts.sh`: the mutants and their runner.
- `logs/`: `muts.status` and one log per mutant.

`git status --short` in the worktree is empty: all mutants are reverted and the original probe file is deleted.