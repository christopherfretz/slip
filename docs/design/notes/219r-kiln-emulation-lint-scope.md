# Design revisit: WP-219, which Rust files the `kiln-emulation` lint checks

Designer: Fable, 2026-12-01. Read at `wp/audit-a3` `7873d2dea`; `origin/main` is `0c460df52`. Nothing was built.

## Decision

**Drop the test-code exemption entirely.** The lint checks every line of every listed `.rs` file under `crates/`. A test that cites the standard to state what it expects carries a per-site marker. The dep-info cross-check, the module walk and the `#[cfg(test)]` skipping are all deleted.

**Split the branch.** The key change (part 1) merges now, without the lint. The lint follows as its own unit, `WP-219-lint`.

## 1. Why no exemption

Every wrong answer in rounds 1 to 3 came from one question: "is this file, or this item, test code?" Answering it needs rustc's module resolution (FR1, FR2) or a build configuration (FR3: P1, P2, P3, N-2). The set of configurations is open: features, profiles, `required-features`, target cfgs, custom cfgs, `RUSTFLAGS`. Any design that still asks the question keeps a residual in the same class.

The exemption also buys almost nothing. I counted the sites on the branch tree with a script that applies the lint's patterns and its ledger-row context rule:

| Where | Unledgered sites today | Status today |
|---|---|---|
| `crates/*/src/`, production lines | 75 (my script says 76) | in the baseline |
| `crates/*/src/`, the 8 test-module files | 1 (`slip_digest/src/expr_profile_tests.rs:187`) | exempt |
| `crates/*/src/`, inside `#[cfg(test)]` items | 6 (`gpat.rs` 1288, 1289, 1366; `order.rs` 297; `relocate/keyless.rs` 857, 982) | exempt |
| `crates/*/tests/` | 23, in 8 files | not in scope |
| `crates/*/examples/`, `crates/slip_kiln/build.rs` | 0 | not in scope |

So the whole exemption machinery, about 700 lines of lint plus a 16-crate fixture workspace, protects 7 comment lines. Widening the scope to all of `crates/` adds 23 more. All 30 are standard citations in comments that explain what a test expects; none says `Kiln has no` or ``mirrors `Sema::``. They sit in about 26 comment blocks, so the cost is about 26 one-line markers, once.

**Does it remove the whole class?** Yes. The lint no longer reads any `cfg`, any `mod` declaration, any `Cargo.toml` or any build output. Which lines are checked is a function of the listed paths alone, so no build configuration and no module shape can change it. P1, P2, P3, N-2, E1 and shapes (a) to (f) have no mechanism left to act on.

**Why all of `crates/`, not only `crates/*/src/`.** With `src/` only, a production file outside `src/` stays unchecked: a `[lib] path`, a `#[path = "../tests/x.rs"]`, a `build.rs`, an example. That is the same class by another route, and FR3's cross-check did not cover it either. Checking every `.rs` file under `crates/` closes it by path.

### The marker

A site is allowed when its context names a ledger row (as today) or holds the text `kiln-emulation: test oracle`. The context is the same as for a ledger row: the line, the `//` comment block it is in, or the block directly above a code line.

- **The marker allows only standard citations**, the patterns that start with `[`. A `Kiln has no` or ``mirrors `Sema::`` site always needs a ledger row, in tests too: a Kiln gap is a Kiln request wherever it is noticed.
- **The marker is honoured anywhere.** The lint does not check that the marked line is test code, because that check is the question this design removes.
- **Trust level.** A marker on production code is a false statement on the line, visible in the diff. That is the trust `ledger row N` already has: a site can name any existing row. Reviewers get it as a named finding class, "an oracle marker on non-test code".
- **Not a ledger row of kind "test oracle".** The ledger is the list of workarounds handed to kiln-helper, each with a defect, a repro and a removal. A row that is not a workaround would blur it.
- **Not the baseline.** The baseline is debt to burn down and is never added to; test expectations are not debt.

### Residuals, named

- **R1.** Rust text compiled into a crate that is not a listed `.rs` file under `crates/`: an `include!` of a file with another extension, a `#[path]` that leaves `crates/`, or code a build script writes to `OUT_DIR`. No such file exists today.
- **R2.** A false marker (above). This is a review class.
- **R3.** Emulation that cites nothing. The lint is pattern-based; this limit is unchanged and is not this class.
- **None** for features, profiles, `required-features`, target cfgs or `--cfg test`.

`xtask/` stays out of scope, as today. It is the harness, not the product, and it holds the lint's own pattern strings.

## 2. If an exemption stayed (rejected)

I do not recommend either form.

- **Opt-in marker verified against dep-info:** closes P1 with `--all-features`, P2 by reading the dev-profile dep-info, and P3 with `--all-features`. Target cfgs, custom cfgs and `--cfg test` stay open. Each extra configuration costs a workspace build in the gate.
- **Absence from every production dep-info:** the same closures and the same residual, and it keeps the item-level `#[cfg(test)]` reader, which N-2 and E1 hit.

Both keep a second copy of rustc's decision in Slip's harness for the sake of 7 lines.

## 3. Split

**Yes, merge part 1 now.** Reasons:
- The key change is sound in every review, and mutant K is killed.
- Main has moved 82 commits since the branch's last merge. Its ledger now ends at row 49, so the branch conflicts again in `docs/requests/kiln-workarounds.md`. Rows 47–67 must become 50–70, the third renumbering. Each further lint round risks another.
- No file under `crates/` depends on the lint.

**How.** The commits mix both parts (`bd64c0b91`, `36308ad3e` and `2751412a2` each touch `crates/` and the lint), so do not cherry-pick. Subtract instead:

1. Branch `wp/audit-a3-keys` from `7873d2dea`. Merge `origin/main`. Resolve the ledger conflict by renumbering the branch's rows by +3 (47–67 become 50–70), with every cite: `keys.rs` (54→57), `ns_refs.rs` (53→56), `units.rs`, `relocate/defined.rs`, `kiln_subject/entities.rs` (52→55), the `api_keys` test `wp219_row51_…` and its comments, the `structured-binding-holder` fixture, `WP-219.md` and the ledger header. Main's own cites of rows 44–49 stay.
2. One commit, "WP-219: the lint leaves this unit":
   - delete `xtask/src/lint/kiln_emulation.rs`, `xtask/src/lint/kiln_emulation_baseline.txt`, `xtask/src/lint/rustc_test_files.rs` and `xtask/tests/rustc_test_files.rs`;
   - `git checkout origin/main --` for `xtask/src/lint.rs`, `xtask/src/lint/real_path.rs`, `xtask/src/ci.rs`, `xtask/tests/ci.rs` and `spec/harness.md`;
   - in `docs/wp/WP-219.md`, cut the lint from the title and scope, delete "The lint on `main`" and the lint parts of the fix-round sections, and add one line pointing at `WP-219-lint`.
3. **Mechanical check:** `git diff origin/main HEAD -- xtask spec/harness.md` is empty.
4. Full `cargo xtask ci` on that head, then merge.

**What the merged part contains:** every change under `crates/` (the key change, its three fixtures, the `api_keys` `wp219_*` tests), ledger rows 50–70 with their `ledger row N` comments in code, `spec/digest-kinds.md`, the `docs/requests/` edits and the trimmed `WP-219.md`. The comments are harmless without a lint and are what the lint will read when it lands.

**Review.** Re-check e reviewed the key change at this head. The delta is a merge of main, a renumbering and a subtraction that step 3 verifies. The coordinator checks the renumbering by subject, as re-check e's Q5 did; I see no need for a fresh independent review of part 1 unless the merge with main touches `keys.rs`, `ns_refs.rs` or `relocate/mod.rs` beyond an auto-merge (git auto-merges all three today).

## 4. The lint package (`WP-219-lint`)

Implementer steps, on a branch off `main` after part 1 merges:

1. `git revert` the subtraction commit to bring the lint back, then change it as follows.
2. **Delete:**
   - `xtask/src/lint/rustc_test_files.rs`, `xtask/tests/rustc_test_files.rs`, and `pub mod rustc_test_files` in `lint.rs`;
   - in `ci.rs`, `RELEASE_CHECK` and `release_step`; the `release` step is main's plain `cargo check --workspace --release --all-targets` again;
   - in `kiln_emulation.rs`: `crate_root`, `inner_cfg_test`, `cfg_test_ranges`, `normalize`, `literal_at`, `offset`, `mod_path`, `ModDecl`, `declared_modules`, `test_module_files`, `lint_test_files`, the test-line skipping in `sites`, and the imports of `real_path` and `rust_tokens`;
   - the `pub(super)` on `is_cfg_test` and `skip_cfg_test_item` in `real_path.rs`;
   - the walk's unit tests (`a_path_attribute_is_read…` through `inline_modules_nest…`, `test_code_is_not_checked`, `an_inner_cfg_test_makes_the_file_test_code`).
3. **Change:**
   - `checked_file(path)`: starts with `crates/` and ends with `.rs`. Nothing else.
   - `sites`: for each line holding a pattern, the site is allowed if its context names a ledger row, or holds `kiln-emulation: test oracle` and every pattern on the line starts with `[`.
   - the "not a file the lint checks" message: drop "or is a test module"; say "outside crates/".
4. **Mark the tree.** Run the lint. For each new site (about 30 at the branch tree, plus whatever main added), add the marker to its comment block if it states a test's expectation, or a ledger row if it records a Kiln gap. Add none to the baseline.
5. **Re-derive the baseline** with `--kiln-emulation-baseline`. The diff against the committed one may only add production sites that main brought in since part 1's merge base; list each in the handback. A line for a test file or a `#[cfg(test)]` item is a mistake.
6. Land the tests and run the mutants below; write the spec text; full gate.

### Spec text for `spec/harness.md` §3.2

Replace the `kiln-emulation` entry up to "A line is a site" with:

> - **`kiln-emulation`.** Every listed `.rs` file under `crates/` is read line by line: sources, tests, benches, examples and build scripts alike. **No line is exempt as test code.** The lint reads no `cfg`, no `mod` declaration, no manifest and no build output, so which lines it checks depends on the listed paths alone and not on a build configuration (WP-219 design revisit: three rounds of deciding "test code", by a walk of the modules and then by rustc's dep-info, each exempted production files in some module shape or configuration).
>
>   A line is a site when it contains one of `[basic.lookup`, `[namespace.`, `[over.`, `[basic.link`, `[basic.def`, `[class.member.lookup`, `[temp.`, `Kiln has no` or ``mirrors `Sema::`` (in a comment, in code or in a string literal alike). Its context is the line itself; the `//` comment block it is in, when it is a comment; and the `//` comment block directly above it. A site is allowed when its context
>   - names a row of the ledger `docs/requests/kiln-workarounds.md` (a `| N |` row of its table) as `ledger row N` (or `ledger rows N, M and K`); or
>   - holds `kiln-emulation: test oracle`, and every pattern on the line is a citation (starts with `[`). The marker says the line states what a test expects and decides nothing in the product. `Kiln has no` and ``mirrors `Sema::`` need a ledger row everywhere. The lint does not check that a marked line is test code; a marker on product code is a review finding.
>
>   Not covered: Rust text compiled into a crate from a file that is not a listed `.rs` file under `crates/` (an `include!` of another extension, a `#[path]` leaving `crates/`, code a build script generates), and code that emulates Kiln without citing a rule.

The baseline paragraphs stay, with two edits: the third violation reads ``names <file>, which is not a file the lint checks (it no longer exists, or is outside crates/); remove the line``, and "Limits of the ratchet" gains: "A site in test code is never baselined: it takes the marker or a ledger row." Delete the "*The authority*" paragraphs and the walk's description. Restore main's text for the `release` step in §2.

### Tests

All in `kiln_emulation.rs`'s unit tests over in-memory texts, plus two in `xtask/tests/ci.rs`. No test builds a cargo workspace. Each finding gets its own `#[test]`, named for the finding, asserting that the site in the named file is reported.

| Finding | Fixture | Pins |
|---|---|---|
| (a) `mod` in a fn body | `fn f() { mod m { #[path = "x.rs"] mod y; } }`, `#[cfg(test)] #[path = "m/x.rs"] mod t;`, site in `src/m/x.rs` | closed |
| (b) `cfg_attr(not(test), path)` | as re-check c | closed |
| (c) `include!` plus `#[cfg(test)] mod` | as re-check c | closed |
| (d) `mod r#async;` | as re-check c | closed |
| (e) `build.rs` module | site in the file `build.rs` loads, and a site in `build.rs` itself | closed |
| (f), V5 | site in `src/tests/mod.rs` | closed |
| MT-1, V6 | `#[path = "other/k.rs"]`, site in `src/other/sub.rs` | closed |
| OC-1 (three) | inner `#![cfg(test)]` file; `cfg_attr(test, path)`; `[lib] path = "src/core.rs"` | checked, on purpose |
| V1 macro-expanded `mod`, V2 `const _` block, V3 `[[bin]] path` | site in the loaded file | closed |
| V4 example loading `../src/ex.rs` | sites in both files | closed |
| P1 non-default feature | re-check e's fixture | closed |
| P2 `debug_assertions` | re-check e's fixture | closed |
| P3 unmet `required-features` | re-check e's fixture | closed |
| P4 `test = false`, P5 `harness = false`, P6 proc-macro, P9 dev-dependency-only crate, P10 | site in the `#[cfg(test)] mod` file | checked, on purpose |
| P7, N-1 | a `.rs` data file read by `include_str!` | checked like any `.rs` file |
| P8 | a file only a doc test includes | checked |
| P11 bench, P12 `harness = false` test | sites in `benches/b.rs`, `tests/h.rs` and the shared file | closed |
| P13, E1 | `mod inner { #![cfg(test)] }` plus a site after it; and a leading `#![cfg(test)]` | both reported |
| N-2 | `build.rs` printing `cargo:rustc-cfg=test`, a site inside a `#[cfg(test)]` item | reported |
| Item level | a site inside `#[cfg(test)] mod tests { … }` | reported |
| E2 | `ci.rs` test: the `release` step passes when the fake cargo prints nothing | the step reads no build output |
| E3 | `ci.rs` test: it passes when cargo prints an artifact message with no `profile.test`; and the command is exactly `check --workspace --release --all-targets` | same |
| R1 | a site in `src/gen.inc` loaded by `include!` is **not** reported | the residual |
| Marker | allows a citation in its block; not across a blank line; not for a site in another block; not `Kiln has no` or ``mirrors `Sema::``; not a line mixing a citation with `Kiln has no`; prose "test oracle" without the prefix does not count | the marker rule |
| Scope | `checked_file` on `crates/a/src/x.rs`, `crates/a/tests/t.rs`, `crates/a/build.rs`, `crates/a/examples/e.rs`, `crates/a/benches/b.rs` (all true); `xtask/src/x.rs`, `crates/a/src/x.txt` (false) | the path rule |

The ratchet tests stay as they are (`a_site_the_baseline_does_not_list…`, the reformatted, moved and multiset tests, `the_committed_baseline_is_the_one_the_tree_derives`). Part 1's tests are untouched.

### Mutants

| Mutant | Must be killed by |
|---|---|
| L1: lines inside a `#[cfg(test)]` item skipped again | item level, N-2, P13 |
| L2: a file with a leading `#![cfg(test)]` skipped | OC-1 inner, E1 |
| L3: a file named by a `#[cfg(test)] mod x;` in the crate root skipped | (c), P1, P2, P4 |
| L4: scope back to `crates/*/src/` | (e), V4, P11, P12, scope |
| L5: a path with a `tests` component skipped | (f), P12, scope |
| L6: marker never honoured | marker (allows) |
| L7: marker honoured for `Kiln has no` | marker |
| L8: a marker anywhere in the file allows every site | marker (another block) |
| L9: marker matched as bare `test oracle` | marker (prose) |
| L10: marker context crosses a blank line | marker |
| L11: non-`.rs` files checked | R1, scope |
| L12: the `release` step reads cargo's JSON and fails on no units | E2, E3 |
| K: the key rule reverted (part 1) | the `api_keys` and rules fixtures, unchanged |

XS1–XS6 and R1–R10 of the earlier rounds have no code left to mutate.

## What the coordinator does next

1. Part 1: the subtraction branch, the +3 renumbering, the empty-diff check, the gate, merge.
2. Open `docs/wp/WP-219-lint.md` from section 4 and hand it out. It is small (deletions, about 26 markers, about 35 tiny tests) and is harness work, not trusted base.
3. Tell reviewers the new finding class: an oracle marker on non-test code.
