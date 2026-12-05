# 265r: the meter's boundary is a type, not a lint

Design revisit of WP-265 (PR #97, head `caa4312b7`), written 2026-12-05 01:56 EST.
This is the design for fix round 2 (FR2). Paths are relative to the Slip repository
unless they start with `265r-rs/`, which is the proof directory beside this note.

## Decision

1. **Type system, not lint.** The guarded data moves into two small *kernel* files whose
   fields are private. Rust's privacy rules then refuse every uncounted read written
   outside a kernel. The raw `&PpRecord` never reaches the inclusion build: the only
   function that holds it beside a view is in the kernel, and that function is the
   entry production calls.
2. **The lint shrinks from 2,005 lines to three clauses** (about 150 lines): each kernel
   file has its pinned BLAKE3 digest; its crate mounts it with one bare `mod <name>;`;
   no `extern crate` item exists. None of them reads Rust beyond adjacent tokens from
   `rust_tokens`. `strip_raw_idents` is deleted with the rest (N-d).
3. **Slip wraps the Kiln record at the boundary; Kiln does not hand out a metered
   view.** What a step costs is Slip's test design, not a fact about the translation
   unit. Kiln is asked for one fact only it can state: how often a record was read
   (request K-1, not blocking). That count makes a differential test possible.
4. **What the meter claims is written down, with its limits.** Two kinds of uncounted
   work are outside it by nature, and the spec says so (see "What stays open").

### Why the lint could not converge

The lint tried to prove, from tokens, a property of types and name resolution: "no
expression in this file has type `&PpRecord`". Aliases, generic bounds, `impl Trait`,
trait methods, macros and crate renames each give that type another spelling, and the
set of spellings is open. The compiler already decides this question exactly. The fix
is to arrange the code so the compiler's answer is the one we need.

### The two kernels

| Kernel | File | Holds | Depends on |
|---|---|---|---|
| A | `crates/slip_digest/src/metered.rs` | `WorkStack`, `WorkIter`, `ChainList<L>`, the trait `ListStore` | std only |
| B | `crates/slip_kiln/src/metered_record.rs` | `MeteredRecord`, `MeteredSlice`, `MeteredIter`, and `Inclusions::from_record` / `from_record_counted` | std, the Kiln types it forwards, `crate::inclusions::{Inclusions, build}` |

Prototypes that compile and pass the proof run: `265r-rs/kernel_digest.rs`, `265r-rs/kernel_record.rs`.
They are the starting text for FR2, to be completed with the accessors the prototypes
leave out (`stack_events`, `onces`, `images`, `skipped_inclusions`).

How kernel B closes the record side:

- `MeteredRecord` has no constructor outside the file. Its fields are private, so a
  struct literal elsewhere is E0451.
- `Inclusions::from_record` and `from_record_counted` are defined **in the kernel**.
  `from_record_counted` builds the view and calls
  `crate::inclusions::build(view, sm, interner, main_file)`. That call fixes `build`'s
  parameters: any other signature fails to compile at the kernel's call.
- So `inclusions.rs` has no value of type `&PpRecord`, under any name. It may still
  *name* the type; it has nothing to read.
- Production (`parse.rs`, `snippet.rs`) and the G2/G3 test call the same kernel entry.
  There is no separate forwarding function left to edit (WA-c).

### The claim (what "cannot be bypassed" means from now on)

In a tree that compiles and passes `cargo xtask lint`:

- **C1.** Code outside a kernel obtains an element of a `WorkStack`, of a `ChainList`,
  or of a record-level sequence of the `PpRecord` given to `Inclusions::from_record`
  only from a kernel function, and each such element costs one step.
- **C2.** The kernels are the bytes that were reviewed, and they are what the two
  crates compile.

Why it is total: guarded data sits in private fields (the compiler; safe Rust has no
other field access, and `forbid-unsafe` holds); the bytes are pinned (clause 1); the
mounted module is that file (clause 2, plus rustc's E0428 and E0761); the names inside
a kernel mean what the review saw, because a kernel calls no bang macro and no crate
root can redirect `::std` (clause 3; rustc itself refuses the macro-made form).

### What stays open (named, not hidden)

- **R1, derived data.** A loop over a plain `Vec` that the build filled by counted
  reads is not counted. Example: collect `record.undefs()` once (n steps), then scan
  the copy for every read. No access rule on the source can see it, and Rust cannot
  count loops over plain data. `WorkStack` and `ChainList` exist because two such
  loops mattered (WP-235 MF-1, MF-2); the rule stays "count inside the loop" for each
  derived loop a cost guard names. A mutant of this kind is **not** a `metered`
  finding; it is a cost-guard coverage finding for that loop.
- **R2, the caller's own work.** `parse.rs` holds the raw record before it calls
  `from_record`. Work it does there is the caller's cost, guarded (if at all) by the
  caller's guards, such as the `relocate_blocks` CPU backstop.
- **R3, inside one element.** A step is one element. Lists inside a row are not
  metered.
- **R4, a record from elsewhere.** A build that preprocesses the file again, or a
  caller that parks an *owned* record in a thread-local for the build to find. A
  borrowed record cannot be parked (E0521, `265r-rs/smuggle_borrow.rs`). K-1's
  differential test catches the second form on the tested path.
- **R5, the build graph.** Replacing a kernel by another module of the same shape, or
  not using it at all (a plain `Vec` as the work stack). For kernel B the compiler
  binds `build` to the kernel's view. For kernel A the exact-count tests are the
  guard, as today (WP-235's Z2 and Z3 mutants).

On-CPU time was considered as the guard for R1 and R2 and rejected. The WA mutants cost
5 to 7 times the honest run at the G3 size. WP-235 requires a 10 times margin for any
on-CPU bound. Reaching it needs about four times the input, which is about 1.7 CPU-s
per gate, and a mutant with a smaller quadratic term still passes. If a
non-cooperative deterministic count is ever wanted, the route is coverage region
counts (`-C instrument-coverage`), as its own package.

## Shape-by-shape closure

"Proved" names the file in `265r-rs/` whose marked line rustc refuses with that code
(`python3 -I rs/check.py` runs all of them). "Pin" means the shape is an edit of a
kernel file, so clause 1 of the lint reports it. Where a shape has an outside-kernel
and an inside-kernel form, both are given.

| Shape (source) | Outside a kernel | Inside a kernel |
|---|---|---|
| Y5, Z1: `record.inner` (235) | E0616, proved `refused_reads.rs` | Z1's `pub(super)` field: pin |
| Y1: `fn as_slice` (235) | E0616, proved | pin |
| Z5, R1: `impl Deref`, also through `use Deref as Dr` (235, 235c) | E0616, proved (alias included) | pin |
| E1b: `type` alias of the iterator (235c) | no effect: the alias names a type whose fields stay private | pin |
| E2: `fn raw(&self) -> &Vec<T>` (235c) | E0616, proved (`v13a` form) | pin |
| E3, v3a to v3c: `IntoIterator` yielding a std iterator | E0616, proved | pin |
| E5b, C13: field-name macro | E0616, proved | needs a visible field: pin |
| E5c, v8: destructuring | E0451, proved `refused_patterns.rs` | pin |
| E6, v6a to v6c, C4, C11: `Deref`/`AsRef`/`Borrow`/`Index<Range>` on a view | E0616 and E0308, proved | pin |
| E7: `pub(crate)` field read in another file | E0616, proved | the visibility change: pin |
| R2: unmetered `ChainList::contains` | E0616, proved | pin |
| N1, N1b: `macro_rules! vec` shadowing | nothing to shadow: a kernel calls no bang macro | adding one: pin, and the kernel rules refuse it |
| N2 to N6: wrong return type, `cfg` twin, `Output = [T]`, capturing closure, `mem::take` | N6: E0616, proved | pin |
| N7: `derive(PartialEq, Debug)` | `==` E0369, `{:?}` E0277, proved | a kernel has no derive: pin |
| N8: renamed or new field | every field of a kernel type is private; no hand list exists | pin |
| N9, N-c: renamed type, or module and types together | no name list exists | file gone or mount line gone: clauses 1 and 2 |
| N10, WA-1: raw record beside the view | as a parameter: E0061 at the kernel's call, proved `sig_extra_param.rs`. Through the view: counted (`265r-rs/ok.rs`: 5 reads times 10 undefs is 50 steps; on the real code G2 fails at 16.4 M steps against 1.024 M) | n/a |
| N12, C12, v14: `r#inner` | E0616, proved | pin |
| v13a: inherent `impl` outside the module | E0616, proved | n/a |
| v15 to v17: a raw record wrapped late or kept in a struct | there is no raw record to wrap; forging a view is E0451, proved | n/a |
| v1, v2, v4, v5, v7, v9 to v12, v13b, v19 to v24: aliases, visibility, nested items, macros, `cfg`, duplicates inside the module | n/a | pin |
| WA-use-as, wa-alias-other-file | E0308 at the kernel's call, proved `sig_alias.rs` | n/a |
| WA-generic | E0308, proved `sig_generic.rs` | n/a |
| wa-generic-where | E0277, proved `sig_generic_where.rs`; the `Borrow` impl it would need is E0616 | n/a |
| wa-impl-trait-param | E0308, proved `sig_impl_trait.rs` | n/a |
| WA-c: trait method on the raw record inside the forward | the forward is in the kernel; on the view the method is E0616, proved | pin |
| N-a: `extern crate dep as std;` | clause 3 of the lint (it compiles: `265r-rs/e1_extern_direct.rs`). Made by a macro: rustc refuses, proved `extern_macro.rs` | n/a |
| N-b: `cfg_attr` with several attributes | n/a | pin (a kernel's only `cfg` is `cfg(test)` on `with_view`) |
| N-d: the lint joins `r#` itself | deleted: the lint matches no field or type name | n/a |
| A decoy second module, also macro-made | E0428, proved `mount_twice.rs`; both `x.rs` and `x/mod.rs`: E0761, proved `mount_both/` | n/a |
| N-4 (friction: `debug_assert!`, `size_hint`, `const fn`) | n/a | no allowlist to extend: edit the kernel, review it against the kernel rules, re-pin |
| C1 to C3 (controls) | n/a | still refused: pin |

## Changes to WP-265 (fix round 2)

Bug class: **a meter that can be bypassed.** FR2 replaces the proof method; it adds no
lint rule. Standing rules apply: no second reader, no fix-up infrastructure, Kiln is
mutable and a missing record is a Kiln request.

1. **Merge `origin/main`** into the branch first (see "Merge with main" below).
2. **Kernel A.** Create `crates/slip_digest/src/metered.rs` from `265r-rs/kernel_digest.rs`.
   - Move `WorkStack` and `WorkIter` out of `walk.rs`'s `mod metered`, and `ChainList`
     out of `units.rs`'s `mod chain_list`. Delete both inline modules and the free
     function `metered_iter`.
   - `ChainList<L>` is generic over `ListStore<T>`; implement `ListStore<DeclId>` for
     `SmallDecls` in `units.rs`.
   - Drop `WorkStack::is_empty` (it was `cfg(test)`; tests use `len() == 0`) and the
     manual `Debug` impl. Fix whatever `{:?}` use that breaks by printing `len()`.
   - Mount it in `crates/slip_digest/src/lib.rs` as `mod metered;`, with no attribute
     and not as the first item of the file.
3. **Kernel B.** Create `crates/slip_kiln/src/metered_record.rs` from
   `265r-rs/kernel_record.rs`, with every accessor today's `MeteredRecord` has.
   - Move `from_record` and `from_record_counted` into it, bodies as in the prototype.
     Their public signatures do not change.
   - In `inclusions.rs`: delete `mod metered`; the old body of `from_record_counted`
     after the shadow line becomes
     `pub(crate) fn build(record: MeteredRecord<'_>, sm: &SourceManager, interner: &Interner, main_file: Option<FileId>) -> Inclusions`.
   - Mount it in `crates/slip_kiln/src/lib.rs` as `mod metered_record;`, same form.
4. **Kernel rules** (checked by the reviewer whenever a pin changes; spec text below):
   private fields only; no bang macro; no derive; no `cfg` or `cfg_attr` except
   `#[cfg(test)]` on `with_view`; std paths written `::std::…`; each `MeteredRecord`
   accessor is one call on the record plus the bump or the slice wrap.
5. **The lint.** Replace `xtask/src/lint/metered.rs` by the three clauses of the spec
   text below. Digests come from `slip_model::hash::content_digest`. Delete
   `strip_raw_idents` and every helper only the old rule used.
6. **Boundary tests.** Add `xtask/tests/metered_boundary.rs` and its models under
   `xtask/tests/metered/`, ported from `265r-rs/` (see "Tests"). The harness copies the two
   real kernel files beside the models and runs `rustc` (`$RUSTC`, else `rustc`).
7. **Z6 and the carry-overs: keep, with one change.** `parse_observer_with_pre`, its
   `swallowed-result` entry, `BurnTicks` and the three `pool.rs` items stay as re-check
   1 accepted them. Cut the cost: delete the four single-axis tests
   (`…_pre_callback_only`, `…_callback_only`, `…_coordinator_only`, `…_worker_only`) and
   set the combined test's burns to `COORD = 10`, `WORKER = 8`, `PRE = 12`, `BURN = 6`
   ticks. The combined bound `ticks >= COORD + (WORKER + PRE + BURN) * parse_runs`
   kills a dropped term as long as the case's natural CPU (about 4 ticks) is below the
   smallest term (10 ticks).
8. **Delete `s3_metered_real_sources_clean`.** The gate's `cargo xtask lint` step is the
   check of the real sources.
9. **WP file.** Rewrite Scope 1 as "the kernels and the three-clause lint (design
   265r)", add the FR2 handback: findings to tests, mutants with SHA-256 before and
   after, the variant probes you ran, and the CI cost table (head against main, CPU
   per test binary).

**Stops.** Stop and report to the coordinator, without patching around it, if:
- S1. `build` or a helper it calls needs a raw `&PpRecord` (for example a helper in
  `ranges.rs`, `openings.rs` or `readings.rs`), or needs a record accessor that would
  hand out something uncounted.
- S2. The G2/G3 step counts differ from re-check 1's head values (404,451 / 1,294,201 /
  88,096), or any exact-count test in `slip_digest` changes. FR2 moves code; it must
  not change a count.
- S3. `rustc` cannot be run from a test under the hosted `check` job.
- S4. A kernel rule cannot be met (a bang macro or a `cfg` is needed).
- S5. `relocate_blocks` stays above 1.5 times main after step 7.

### Merge with main

`git merge origin/main`. Kiln's pin: take main's.
- `spec/harness.md`, lint table: take main's rows. `swallowed-result` is main's row
  with `parse_observer_with_pre` added after `parse_observer_with`. `metered` is the
  row below (neither side's text survives). `retired-causes` is main's, after
  `metered`.
- `spec/harness.md` §3.2: main's bullets; the `metered` bullet is replaced by the text
  below; the `swallowed-result` bullet keeps the branch's addition.
- `xtask/src/lint.rs`: both `mod metered;` and `mod retired_causes;`; `LINTS` and
  `check` in main's order (`…, "swallowed-result", "metered", "retired-causes"`).
- `xtask/tests/lint.rs`: everything of main's, including `s3_retired_causes`; the
  branch's `s3_swallowed_result_parse_observer_with_pre`; the metered tests of this
  note in place of both sides' metered tests.

## Spec changes

`spec/harness.md` §3, the table row:

```
| `metered` | The kernels behind the digest and inclusion cost meters are the reviewed ones and are what their crates compile (WP-235, WP-265, §3.3): each file of the table `KERNELS` of `xtask/src/lint/metered.rs` has its pinned BLAKE3 digest; its crate's `src/lib.rs` mounts it with one bare `mod <name>;`; no `.rs` file under `crates/` or `xtask/` holds an `extern crate` item. |
```

`spec/harness.md` §3.2, the bullet:

```
- **`metered`.** `KERNELS` lists, for each kernel, its crate directory, its
  module name and the BLAKE3 digest of its file `<crate>/src/<name>.rs`
  (`slip_digest` / `metered`, `slip_kiln` / `metered_record`). Files are
  tokenised with the textual Rust tokeniser; the lint matches adjacent
  tokens only. For each kernel whose `<crate>/src/lib.rs` is listed in the
  repository:
  1. the kernel file is listed and the digest of its bytes is the pinned
     one (else, without a line, ``kernel file missing`` or ``kernel
     changed: BLAKE3 <got>, pinned <want>; review it against
     spec/harness.md §3.3 and re-pin``);
  2. in `lib.rs`, the tokens `mod <name>` occur exactly once, are followed
     by `;`, are inside no `{`, `(` or `[`, and the token before `mod` is
     `;` or `}` (else ``mounts `<name>` <n> times``, or at its line ``the
     kernel `<name>` is mounted by one bare `mod <name>;` ``); and
     `<crate>/Cargo.toml`, if listed, has no `path` key in a `[lib]` table
     (``the kernel's crate root is `src/lib.rs` ``).
  Independently of the table, in every listed `.rs` file under `crates/`
  or `xtask/`:
  3. the token `extern` directly followed by `crate` is a violation at its
     line (``an `extern crate` item can rename a crate root under a
     kernel``).
  A kernel whose `lib.rs` is not listed is skipped: its crate is absent.
```

`spec/harness.md`, new section after §3.2:

```
### 3.3 Metered kernels

A cost guard counts steps instead of time (§1). The count is sound only
if every read of the guarded data is counted. The guarded data therefore
sits in the private fields of types defined in two kernel files, and
Rust's privacy rules refuse a read written anywhere else.

| Kernel | Guarded data | Counted reads | Ends the metering |
|---|---|---|---|
| `crates/slip_digest/src/metered.rs` | the elements of a `WorkStack` and of a `ChainList` | `pop`, and each element a `WorkIter` yields | `into_vec`, `finish` |
| `crates/slip_kiln/src/metered_record.rs` | the `PpRecord` given to `Inclusions::from_record` | each element a `MeteredIter` yields, each `get` and index, each call of a scalar accessor | nothing |

`Inclusions::from_record` and `from_record_counted` are defined in the
second kernel. They are the only functions that hold the record beside
its view, and they pass the view alone to `inclusions::build`.

**The claim.** In a tree that compiles and passes `metered`, code outside
a kernel obtains an element of the guarded data only from a kernel
function, and each element so obtained costs one step.

**Not claimed.** (1) Loops over data the caller derived from counted
reads: each such loop that a cost guard names counts inside the loop
(WP-235 MF-2). (2) Work a caller does on its record before the call.
(3) Lists inside one element. (4) A record the build obtains otherwise
than as its argument. (5) A crate that does not use the kernel: the
exact-count tests of §Tests guard that.

**Kernel rules.** A kernel file:
- gives every field of every type no visibility modifier;
- hands out guarded data only through a function that counts each
  element, or through a listed "ends the metering" function;
- implements for its types only `Default`, `Clone` and `Copy` (views),
  `Iterator` with `next` alone, `IntoIterator` into its own metered
  iterator, and `Index<usize>` with `Output = T`;
- calls no bang macro and has no `derive`, no `cfg_attr`, and no `cfg`
  other than `#[cfg(test)]` on `with_view`;
- names std through `::std::`;
- in `metered_record.rs`, builds a `MeteredRecord` only in
  `from_record_counted` and `with_view`, and gives each accessor exactly
  one call on the record.

A change to a kernel, or to `KERNELS`, is reviewed against these rules by
an independent reviewer before it merges, whatever the package's
trusted-base line says.
```

`spec/harness.md` `## Tests`: add the test names of the next section where the file
lists lint tests. `swallowed-result` text: unchanged from FR1.

## Tests

All permanent, none `zz`. Every re-check 1 probe and mutant has a row.

**`xtask/tests/lint.rs`**
- `s3_metered` (rewritten). The shared fixture carries both real kernel files
  (`include_str!`) and the two mount lines, and reports nothing. That is also the check
  that the committed pins match the committed kernels, at the cost of two hashes. Then
  one fixture per clause, each with its exact violation list: a changed byte; a
  changed comment; kernel file missing; mount line missing; `#[path = "x.rs"] mod
  metered;`; `mod r#metered;`; `mod metered {}` beside the mount (count 2); the mount
  inside `m! { … }`; the mount as the file's first item after `#![…]`; `[lib] path`;
  `extern crate a as std;`; `extern crate` inside a string and a comment (no
  violation); a crate without `lib.rs` (skipped).
- `s3_metered_kernel_edits_are_refused`. One table-driven test: each in-kernel shape of
  the closure table as a patch `(id, old, new)` of the real kernel text. It asserts
  the patch applied and that the result is exactly one `kernel changed` violation.
  Port the ids from the branch's five `s3_metered_*` tests and add `N-b`. These are
  fixtures of one rule; they keep each found shape on record at no cost.
- `s3_swallowed_result_parse_observer_with_pre`: as on the branch.
- Deleted: `s3_metered_review_235c_evasions_refused`,
  `s3_metered_review_265_evasions_refused`, `s3_metered_dead_entries_and_n4_allowed`,
  the three `s3_metered_variant_probes_*`, `s3_metered_real_sources_clean`. Their
  shapes move to the two tests above or to the boundary tests below.

**`xtask/tests/metered_boundary.rs`** (new; models in `xtask/tests/metered/`, from `265r-rs/`)
- `wp265_outside_reads_do_not_compile`: `refused_reads.rs`, `refused_patterns.rs`,
  `refused_index.rs`. rustc's `(file, line, code)` set equals the `//~` marks.
- `wp265_build_cannot_take_the_raw_record`: `sig_alias.rs` (WA-use-as,
  wa-alias-other-file), `sig_generic.rs` (WA-generic), `sig_generic_where.rs`,
  `sig_impl_trait.rs`, `sig_extra_param.rs` (N10). Each fails at the kernel's call of
  `crate::inclusions::build(` with the marked code.
- `wp265_a_kernel_cannot_be_mounted_twice_or_redirected`: `mount_twice.rs` (E0428),
  `mount_both/` (E0761), `extern_macro.rs`.
- `wp265_a_borrowed_record_cannot_be_parked`: `smuggle_borrow.rs` (E0521).
- `wp265_counted_spellings_compile_and_count`: `ok.rs` builds with `-D warnings` and
  its assertions hold (N10 through the view costs reads times undefs).
- The stand-in Kiln types (`stubs.rs`) must offer every name the real kernel B uses.
  If the kernel fails to compile against them, the test fails and says which name.

**`crates/slip_kiln/src/inclusions.rs`, `mod tests`**
- `wp265_view_accessors_cost_what_they_hand_out`: through `with_view` on a real record:
  a full iteration of each slice costs its `len()`; `get`, index and each scalar
  accessor cost 1; `len` and `is_empty` cost 0.
- Unchanged: `wp235_mf2_compact_reads_undef_scan_is_killed_by_counter`; in
  `slip_digest`, `rules::wp180_fr3_from_record_is_not_quadratic_g2_g3` and the
  `wp235_mf1_*` / `wp235_mf2_*` exact-count tests.

**`crates/slip_refactor/tests/relocate_blocks.rs`**:
`driver_cpu_backstop_counts_the_front_end_thread` (combined, new burns).
**`crates/slip_exec/tests/pool.rs`**: as on the branch.

**Mutants that must die** (handback: SHA-256 before and after, the killing test or build
error):

| Mutant | Killed by |
|---|---|
| WA-use-as, WA-generic (re-check 1), applied to `build`'s signature | the build: E0308 at the kernel's call |
| WA-forward-method (re-check 1), applied to `from_record` | `cargo xtask lint`: `kernel changed` |
| N10 as an extra parameter | the build: E0061 |
| N10-view (through the view) | `rules::wp180_fr3_…_g2_g3` |
| R1 (`use Deref as Dr` in the kernel), R2 (unmetered `contains` in the kernel) | `cargo xtask lint` |
| K-witer: `WorkIter::next` stops counting, pin updated | the `wp235_mf1_*` tests |
| K-miter, K-get, K-scalar: `MeteredIter::next`, `MeteredSlice::get`, `MeteredRecord::def` stop counting, pin updated | `wp265_view_accessors_cost_what_they_hand_out` |
| M-pin, M-mount, M-extern: each lint clause dropped | `s3_metered` |
| M-marks: the boundary harness accepts any error | `wp265_outside_reads_do_not_compile` on a model with one mark removed (a self-test in the same file) |
| Z6, Z6-start, Z7, Z8 | `driver_cpu_backstop_counts_the_front_end_thread`, 5 of 5 runs each |
| C, E, K (`pool.rs`) | as in FR1 |

**After Kiln's K-1** (a small follow-up package, not FR2):
`wp265_raw_reads_equal_forwarded_reads`, beside G2 in `crates/slip_digest/tests/rules.rs`.
Kernel B adds, around each forwarded call, the difference of the record's audit count
to a second counter. The test asserts that the audit count's growth over
`from_record_counted` equals that counter. Any read of the record that did not go
through a forward makes the two differ, however it was spelled. Mutant K-door (the
kernel gains `fn raw(&self) -> &PpRecord`, pin updated, and `compact_reads` rescans
through it) must fail this test by its counts, not by time.

## Kiln requests

- **K-1 (new, not blocking FR2, low priority): a read audit on `PpRecord`.**
  `pub fn audit_reads(&self) -> u64`: how many calls of this record's public `&self`
  accessors have been made so far, `audit_reads` itself excluded. Deterministic.
  Whether nested calls inside Kiln count is Kiln's choice (Slip measures differences
  around its own calls). Always compiled, or behind a cargo feature that Kiln names.
  - *Design part for Kiln:* how the count stays total when an accessor is added
    later. Suggestion: the construction of this note. The fields move into a private
    module whose single shared-borrow door bumps the count.
  - Why Kiln: only the record can say it was read. Slip cannot observe a read of a
    plain slice.
- **Carried, unchanged (round 0, N-3):** `FrontEndReport::thread_cpu`, the
  `kiln-front-end` thread's CPU from spawn to exit, for parses that never call back
  and for teardown. Check that it is on the consolidated list.
- Not requested: a metered view from Kiln.

## Cost

| Test binary | main | PR head | FR2 target | How |
|---|---|---|---|---|
| `xtask --test lint` | 0.25 CPU-s | 5.3 | about 0.3 | `s3_metered_real_sources_clean` deleted; the new tests hash a few small files |
| `xtask --test metered_boundary` | none | none | about 1.5, at most 2 | 12 `rustc --emit=metadata` runs on std-only models and one linked control. Measured here: 14 runs, 1.4 CPU-s |
| `relocate_blocks` | 6.1 CPU-s | 10.3 | about 6.3 (1.03 times main) | one combined run with 62 ticks of burn (0.62 s) in place of five runs with 5.0 s |
| `slip_exec --test pool` | 0.7 | 0.6 | 0.6 | unchanged |
| `cargo xtask lint` step | | | lower than head | 2,005 lines of token walking over three files become two hashes and one token scan |

The handback reports the measured values, CPU and wall, head against main.

## Proof directory

`265r-rs/check.py` (run as `python3 -I check.py` inside `265r-rs/`, rustc 1.95.0 on `PATH`)
compiles every model and compares rustc's errors with the marks. Last run: all 12
refused as marked, `ok.rs` clean with `record steps 57`, and `e1_extern_direct.rs`
compiling (which is why clause 3 exists).
