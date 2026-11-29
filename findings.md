MF1 is closed and decision 7 holds after this fix round. But SF1 and SF2, which the round meant to close, still have open variants: five new should-fix findings, none of which loses an insertion or an obligation. Writing `/Volumes/AgentWork/slip-helper/.build/review-174/c/findings.md` was refused, so the full text is here.

## WP-174 FR2 re-check (PR #26, head 4916310e, worktree rev-174b)

MF1 is closed: every path that computes landings or `Declared.tokens` fails closed, with debug assertions on and off, and `slip check` reports it (exit status 3). Decision 7 holds after SF1, SF2 and the two sweep fixes: every spelled piece in about 31,000 built sets has exactly one obligation at its exact range, and no insertion is lost. SF3 is closed: all 14 mutants are killed by the PR's own tests.

The open problems are all in the SF1 and SF2 classes:
- A copy that starts at the newline of a backslash-newline still joins the insertion to the previous line.
- A backslash followed by whitespace before the newline is not treated as a splice.
- The last insertion in a batch, if it ends in `\`, still joins the bound token's line.
- Root and copy paths still produce different text in four shapes, and one of them reorders insertions.

Verify would catch the changes in meaning these cause.

### FR1 re-check items

| Item | Status | Evidence |
|---|---|---|
| MF1 | **closed** | See question 1. The three FR1 probes and 5 variants now fail closed: `DependentWithInsertions` from `layout`, `dependent_landings` and `landings`; `Invalid("…dependent…")` from `plan` and `build`. Nothing panics, with debug assertions on or off (`CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false`). |
| SF1 | **open (variants)** | Closed for the shapes the FR1 re-check reported: root and copy, LF and CRLF, tabs, depth 2. Open for SF-A, SF-B and SF-C below. |
| SF2 | **partly closed** | Moving leading `[ \t]*` past the insertion now matches the root byte for byte, including consecutive leading insertions at depth 1, 2 and 3. Three divergences remain: SF-D (order), N-1 (blank line), N-2 (whitespace placement). |
| SF3 | **closed** | `zzb_inner_copy_conjuncts` is adopted and the `;` case is in. B3, B7, B8 and N2 are killed by PR tests. |

### wrong-answer
None found:
- **Obligations:** each spelled piece got exactly one obligation at its exact range. That covers 15,185 built differential sets, 20,000 root sets and 50 named shapes, in LF and CRLF.
- **Losses:** none. Every set where an insertion would have nowhere to go was refused with "the edit is not effective … no copy carries it" (131 cases), never dropped silently.
- **Dependent landings:** none was computed wrong; every such set was refused.

### must-fix
None.

### should-fix

**SF-A. A copy that starts at a splice's newline still splices the insertion.**
- **Where:** `crates/slip_apply/src/compose.rs:43-52` (`preceded_by_line_splice`), called at `:395` on the expansion buffer.
- **Why:** the `\` is outside the copy and the `\n` is inside. The buffer is `"\n…"`, so `line_start = 1` and `prev = 0`, and the check cannot see the `\` in the enclosing buffer. Because `line_start != 0`, `leading_insert` is not set either, so `append` (`:79`, `:85`) never checks.
- **Repro:** pre-image `x = 1; \\\nfoo;\n`, with `rep(8,13)=copy(8,13)` and insertion `G1;` before `foo` at 9.
  - Root gives `x = 1; \\\n\nG1;\nfoo;\n`.
  - Copy gives `x = 1; \\\nG1;\nfoo;\n` (spliced).
- **Variants:** CRLF fails the same way when the copy starts at `\r` (`rep(8,15)`) or at the `\n` of `\r\n` (`rep(9,15)`).
- **Clang:** with `#define G 2` as the insertion, `clang++-19 -fsyntax-only` gives `expected unqualified-id`, because the directive is joined to `int a = 1;` (`clang-out/splice-copy-from-newline{,-crlf}.cpp`).
- **Frequency:** 40 of 15,185 generated sets, all with a copy whose `lo` is just past a `\`.
- **Fix:** when `in_expansion` and the buffer before `line_start` is only a line ending at offset 0, record a deferred break on `Expansion` (like `leading_insert`). `append` then inserts `eol` after that line ending when `self` ends in `\` or `\` `\r`. Test LF, CRLF and the `\r`|`\n` cut, at depth 1 and 2.

**SF-B. A backslash, whitespace, then a newline is not treated as a splice, but clang splices it.**
- **Where:** `compose.rs:43-52`.
- **Repro:** pre-image `int a = 1; \\ \nint b = 2;\nint c = G + b;\n`, with `#define G 2` inserted before `int b`.
  - Output is `int a = 1; \\ \n#define G 2\n…`.
  - clang-19 splices the lines (warning "backslash and newline separated by space") and then fails with `expected unqualified-id` (`clang-out/splice-bs-space-root{,-crlf}.cpp`).
- **Fix:** skip trailing `[ \t\f\v]` before the line ending when looking for the `\`. Do it in `preceded_by_line_splice` and in the per-batch check at `:414`.

**SF-C. The sweep's batch fix covers only `idx > 0`.**
- **Where:** `compose.rs:414` and `:427`. After the last insertion of a batch, or a lone insertion, nothing breaks a splice before the bound token's line.
- **Repro:** pre-image `int b = 2;\nint c = b;\n`, with two insertions at 0: `int s5d = 1;` and `int s5e = 2; // tail \`.
  - Output is `…int s5e = 2; // tail \\\nint b = 2;\nint c = b;\n`, which comments out `int b = 2;`.
  - clang: `use of undeclared identifier 'b'` (`clang-out/batch2-last-bs-root{,-crlf}.cpp`).
- **Fix, one of:**
  - push one more `eol` when `out` ends with a splice after the last insertion's line ending;
  - refuse, as `Invalid`, any insertion whose bytes end in `\` (optionally followed by `[ \t]`).

**SF-D. A copy reorders insertions that the root orders by offset.**
- **Where:** `crates/slip_model/src/landings.rs:825-828`. Carried insertions are sorted by `(at.clamp(c.lo,c.hi), side, rank)`, but the root sorts by `(at, side, rank)` (`:844-848`).
- **Why:** two insertions bound to one token at different offsets in its leading whitespace both clamp to `c.lo`, and are then ordered by rank.
- **Repro:** pre-image `  foo;\n`, with `ins(0, Before, rank 1, tok 2..5, "G1;")` and `ins(2, Before, rank 0, tok 2..5, "G2;")`.
  - Root gives `  G1;\n  G2;\n  foo;\n`.
  - With `rep(2,6)=copy(2,6)`, the copy gives `  G2;\n  G1;\n  foo;\n`.
- **Clang:** with `#define G 1` at 0 and `int s62 = G;` at 2, the copy path puts the use before the define: `use of undeclared identifier 'G'` (`order-copy.cpp`; `order-root.cpp` parses).
- **Frequency:** 50 of 15,185 generated sets.
- **Fix:** sort by `(ie.at, ie.side, ie.rank)`, or `(clamp, ie.at, side, rank)`. Clamping preserves order, so batches by clamped position stay contiguous. Add a root-versus-copy test.

**SF-E. Spec §7.1 claims more than the code does.**
- **Where:** `spec/edits.md:1513-1516`, which promises "breaking the line after code or a preceding backslash-newline line splice, and moving leading `[ \t]*` indentation after the insertion identically on root and copy paths".
- **Counterexamples:** SF-A, SF-B, SF-D, N-1 and N-2.
- **Fix:** either narrow the wording to what is guaranteed, or fix the code to match it.

### note

**N-1. Extra blank line on the copy path.** An `after` insertion at a copy's `hi`, just before a line ending, gets one.
- **Where:** `compose.rs:361`. Inside a copy, `next_byte` is `None` at `pos == hi`, so the insertion's line ending is always pushed, and the outer one follows.
- **Repro:** `  aa;\n  bb;\n`, with `rep(2,5)=copy(2,5)` and `ins(5, After, tok 4..5, "G1;")`. Root gives `  aa;\n  G1;\n  bb;\n`; the copy gives `  aa;\n  G1;\n\n  bb;\n`. The `eof-nl-*` shapes show it too.
- **Impact:** formatting only, but it is the most common divergence (about 600 of 15,185).
- **Fix:** record a trailing marker on the expansion, analogous to `leading_insert`, so `append` can drop the insertion's line ending when the outer next byte is one.

**N-2. Whitespace placement differs.** This happens when a copy that begins with whitespace follows code.
- **Where:** `compose.rs:390-398`. Inside an expansion, a buffer starting with `[ \t]+` looks like the start of a line (`line_start == 0`), so the whitespace is moved after the insertion. At the root it stays as trailing whitespace on the code line.
- **Repro:** `  bb ) ;\n…`, with `rep(4,15)=copy(4,15)` and an inner `rep(4,5)=copy(4,5)`. Root gives `  bb \n  Q1z;\n) ;`; the copy gives `  bb\n  Q1z;\n ) ;`.
- **Impact:** whitespace only (312 of 15,185).

**N-3. `Layout::landings()` and `Layout::for_each_spelled()` still accept a layout with insertions** (`landings.rs:195`, `:204`).
- With debug assertions they panic: "post-image landing length matches planned size" (23 vs 26).
- Without them they return pre-insertion offsets: `(15,18)` where `bar` is at 18..21.
- No production caller does this: `build` calls `for_each_spelled` only without insertions, and the free `landings()` now refuses. These methods should refuse too.
- The free `landings()` refuses every set with insertions as `Invalid` (`:876`), not only sets with dependent pieces. Spec §6.2 mentions only `DependentWithInsertions`.

**N-4. `reduce` reports MF1 as `ReduceError::Io`** (`crates/slip_reduce/src/lib.rs:729`).
- The CLI maps it to `Input`, so the exit status is 3 and correct (`crates/slip_cli/src/transform/reduce.rs:70`). The variant is misleading.
- Reduce fails on its own output, which matches the ruling. It means one transform emitting a dependent piece and another an insertion makes the whole round fail. That is acceptable only while no transform emits insertions.

**N-5. The handback's "Fix round 2 mutations killed" table lists only the 7 FR2 mutants.** The sweep and its 4 mutants are not documented, so "11/11" cannot be checked from the handback.

### Question 1: MF1
- **The three `zzb_dependent_*` probes now fail closed.**
  - My rewrite, `zzc_mf1_fr1_probes_now_fail_closed`, asserts `Err(DependentWithInsertions)` from `layout`, `dependent_landings` and `landings`, and `Err(Invalid(∋"dependent"))` from `plan` and `build`, inside `catch_unwind`.
  - It passes with debug assertions on and off. In the release-path logic, the guard at `landings.rs:688` returns before `collect_landings`.
- **Variants (`zzc_mf1_variants`) all fail closed:**
  - a dependent replace reached only through a copy;
  - a dependent piece in an insertion that only a copy carries;
  - an insertion whose own `Copy` piece draws in a dependent replace;
  - a dependent second piece in a different file from the insertion.

  Controls:
  - without insertions, the dependent landing is exact (`(foo+2, foo+5)`);
  - with insertions but no dependent piece, `layout` is OK and the tokens are empty.
- **Every path reaches the check.** The non-test callers are:
  - `slip_reduce::declared` (`declared.rs:92-94`, through `has_dependent`, `dependent_landings`, `layout`), which `reduce` (`lib.rs:729`), `check::derived_declared` (`check.rs:101`) and `check::given_within` (`check.rs:541`) all call;
  - `slip_apply::{plan, build_into}` (`build.rs:25-31,85`), through `layout`.

  No other crate calls `collect_landings`, `landings` or `dependent_landings`.
- **Nested pieces are seen.** `Piece` is flat, and a `Copy` refers to ranges whose edits are themselves in `set.edits`. Scanning `set.edits` and `set.insertions.edits` therefore finds a `Dependent` piece at any depth, as the copy variants confirm.
- **`slip check` reports the error.** `zzc_slip_check_dependent_with_insertions` runs the real `slip reduce`, publishes the set with its replace turned into a `Dependent` piece, then runs the real `slip check`. It exits 3 with stderr `slip: the edit set's declared changes: edit set combines insertions with dependent pieces: …`.
- **Reduce, end to end.** `zzc_reduce_dependent_inside_insert_claim`: a dependent piece inside an insert claim makes `reduce` fail by name. When the insertion is contested instead, the set has 0 insertions and the dependent token lands (1 token).
- **Spec.** The §6.2, §7.1 and WP-154 §5.2 amendments match the code, apart from N-3's `landings()` scope and SF-E.

### Question 2: decision 7 shapes (`zzc_q2_shapes`, LF and CRLF; outputs in `clang-out/`)
All 50 shapes give exactly one obligation per spelled piece at its exact range, and no key is lost:
- a splice before an insertion: at the root, on the copy path, and on the copy path at depth 2;
- a splice with tab and space indentation, at the root and on the copy path;
- consecutive leading insertions in a copy, at depth 1 (3 insertions on 2 tokens) and depth 2;
- two leading copies after code;
- an insertion at byte 0, at the root and on the copy path;
- an insertion at EOF, with and without a final newline, at the root and on the copy path;
- a batch of 3 whose middle one ends in `\`: at the root, on the copy path, and after code;
- a batch whose last one ends in `\`;
- two insertions separated only by whitespace, at the root and on the copy path;
- a copy that starts at a splice's newline;
- two offsets that a copy clamps together.

`clang++-19 -std=c++20 -fsyntax-only` passes on every intended shape. The failures are:
- `splice-bs-space-*` (SF-B);
- `splice-copy-from-newline-*` (SF-A);
- `batch2-last-bs-root*` (SF-C);
- `order-copy*` (SF-D);
- `ws-gap-root*`, which is a probe artifact: its `SLOT` placeholder is left in place.

### Question 3: root against copy
- **Generator:** `zzc_q3_root_vs_copy_differential` made 20,000 pre-images.
  - Line endings LF, CRLF or mixed; tabs and spaces; `\` splices; sometimes no final newline.
  - 1 to 4 insertions each: `before` at the token, `before` in the leading whitespace, or `after` at the token's end.
- **Root builds:** every one passed decision 7 and the own-line check.
- **Copy wrappings:** each set was then wrapped in identity copies of four kinds:
  - a single copy (4,524);
  - nested copies (811);
  - a split copy, `[copy(lo,m),copy(m,hi)]` (3,678);
  - two separate copies (1,228).
- **Results:** 15,185 built and 131 were refused as not effective. Of those built, 14,149 match the root byte for byte, with identical obligations. The rest:

| Divergence | Count | Finding |
|---|---|---|
| Extra blank line | 600 | N-1 (that bucket also holds some SF-A cases) |
| Whitespace placement | 312 | N-2 |
| Insertion order | 50 | SF-D |
| Joined to a spliced line | 40 | SF-A |
| Any other semantic difference | 0 | none |

Most hand-written cases in `zzc_q3_hand_differentials` match the root:
- an offset in the indentation;
- a copy starting mid-indentation;
- a copy of the whole line;
- nested copies with CRLF;
- a split between adjacent `after` and `before` insertions;
- an `after` insertion at a copy's `hi` mid-line;
- depth 2 after a splice.

The ones that differ are `after-at-copy-hi-before-eol` (N-1), the three `copy-starts-at-splice-*` cases (SF-A) and `order-two-offsets` (SF-D).

### Mutation table (one at a time, each reverted with `git checkout`)
In the baseline the PR's tests pass. Two of my probe files fail by design: `zzc_q3_hand_differentials` (SF-A, SF-D, N-1) and the FR1 file's three `zzb_dependent_*`, which `unwrap()`.

| # | Mutant | PR tests | My probes |
|---|---|---|---|
| B3 | drop `ie.token.hi <= c2.hi` | killed: `zzb_inner_copy_conjuncts`, `zz_inner_copy_of_unrelated_edit_suppresses_travel` | killed: FR1 conjuncts |
| B7 | only the first carried replace is consulted | killed: same two tests | killed: FR1 conjuncts |
| B8 | `;` counted as whitespace in `append` | killed: `insert_copy_indent_matches_root`, `adv_nested_copies_depth3_…` | killed: `zzc_q3_root_vs_copy_differential` |
| N2 | incremental POST_MAX check off | killed only by the lib test `compose::tests::post_max_enforced_incrementally_…` | survives |
| MF1a (neon) | layout guard off | killed: `adv_cross_file_dependent_with_insertions`, 3 `zzb_dependent_*`, `declared_refuses_…`, `adv_declared_…` | killed: `zzc_mf1_*`, `zzc_reduce_…` |
| MF1b (neon) | `has_dependent` ignores insertions | killed: 2 `zzb_dependent_*`, `declared_refuses_…` | killed |
| SF1 (neon) | `preceded_by_line_splice` always false | killed: `insert_after_backslash_newline_…`, 3 `adv_*` | killed: differential |
| SF2 (neon) | `append` never moves `pending_ws` | killed: 7 tests | killed: `zzc_q2_shapes`, differential |
| C1 | sweep's batch-splice break off (`:414`) | killed: `adv_line_splice_chains_macros_and_double_backslash` | not killed |
| C2 | emit_insertions never extends `leading_insert` | killed: `adv_consecutive_leading_insertions_in_copy_matches_root` | not killed |
| C3 | `append` extension uses `other_split` without `self.bytes.len()` | killed: same test | not killed |
| C4 | splice test ignores CR | killed: 4 tests | killed: differential |
| C5 | `append` ignores `spliced` | killed: 4 tests | not killed |
| C6 | spells after the split not shifted (decision 7) | killed: 4 tests | killed: `zzc_q2_shapes`, differential, FR1 generator |

These are 4 of neon's 11 mutants (reconstructed from the handback table) and 6 of mine (C1 to C6). All 14 are killed by the PR's tests.

### Question 5: regressions
- **`-p slip_model -p slip_apply -p slip_reduce`:** 655 passed and 4 failed. The 4 are the probes that fail by design. The PR's own tests are all green: 24 in `slip_apply --test insertions`, 16 in `slip_reduce --test insertions`.
- **`slip_cli` targets** (`insertions`, `identifier_obligation`, `stages`, `zz_review174c_cli`): 4, 2, 43 and 1 passed. The fix round itself touches no `slip_cli` code.
- No status 137 and no `capped-run` kills.

### Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-174/c/`:
- `zz_review174c_apply.rs` (belongs in `crates/slip_apply/tests/`)
- `zz_review174c_reduce.rs` (belongs in `crates/slip_reduce/tests/`)
- `zz_review174c_cli.rs` (belongs in `crates/slip_cli/tests/`)
- `mut3.py`, `run-muts.sh`, `run-base.sh` and `run-reg.sh`: the mutants and their runners
- `logs/`: `muts.status`, `reg.status` and one log per mutant and run
- `clang-out/`: the 48 post-images that were syntax-checked

`git status --short` in the worktree is empty. All mutants are reverted, the original probe files are deleted, and `/build/slip-helper/zzc-174c` is removed.