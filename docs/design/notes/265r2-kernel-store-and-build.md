# 265r2: kernel A owns its store and its counter; cargo answers for the build

Design revisit 2 of WP-265 (PR #97, head `d6c3c973f`), written 2026-12-05 04:41 EST.
It amends design 265r (`docs/design/notes/265r-typed-boundary.md`) and is the design for
fix round 3 (FR3). Paths are relative to the Slip repository unless they start with
`265r2-rs/`, which is the proof directory beside this note. Everything 265r says that this
note does not change still holds; kernel B is not touched.

## Decisions

1. **Kernel A keeps its elements in its own `Vec`.** `ChainList<T>` holds a private
   `Vec<T>`; the trait `ListStore` and its impl in `units.rs` are deleted. `finish()`
   returns the `Vec`, and `chain` builds its `SmallDecls` after that. To keep `chain`
   free of a heap allocation per call, the caller lends a reusable buffer
   (`ChainList::with_buffer`), which is moved in and comes back from `finish`.
2. **The rule that closes the class is parametricity.** A kernel function whose type
   parameter has no bound cannot call any code of that type but its destructor; the
   compiler guarantees it. §3.3 therefore lists every bounded parameter of the two
   kernels (three, none of which receives guarded data) and forbids any other. A
   kernel defines no trait. The check is: read the kernel's generic parameters.
3. **The count goes into a counter the kernel owns; nobody forwards it.** A new kernel
   type `Steps` only grows. A list is bound to one `Steps`, once, and each counted read
   is in that counter at once. `take_visits` is deleted and `clear` keeps the count.
   This is the shape kernel B already has. What stays with the caller is which
   counter a list is bound to, and reporting the counter unaltered; the spec says so.
4. **Cargo answers the two manifest questions.** `cargo metadata` states which file is
   the kernel crate's root and which extern names the crate gets. The lint's own
   reader of `Cargo.toml` is removed from `metered`. The full resolve is needed, not
   `--no-deps`: the extern name is the dependency's *library* name, which only the
   resolve states (`265r2-rs/cargo_facts/dep_libname`, a new route found while writing this).
5. **The toolchain and its configuration are the gate's, and are named as not
   claimed.** The set of ways to change what rustc is given (flags, wrappers, sysroot,
   another rustc, cargo configuration outside the repository) is open, as the set of
   token spellings was. The lint keeps two tripwires for the two routes re-check 2
   showed, and the spec calls them tripwires.
6. **A small closed attribute set and "no trait" are checked by tokens on the pinned
   text.** Both are purely syntactic, so adjacent tokens decide them exactly. They
   matter when a kernel is re-pinned. Copies of a kernel (`#[path]`, `include!`) need
   no rule: a copy has other types. One model records why.
7. **The kernel-edit table calls the pin check directly**, with no fixture, no `git`
   and no other lint per row.
8. **Convergence: finish C1 here, and stop extending C2.** See "Convergence".

### Why the store was a hole in the design, and why this closes it

265r put the elements behind a trait the caller implements, so the caller's `push`,
`len` and `as_slice` ran with every element in hand. Privacy protects fields. It does
not protect data a kernel passes to code it does not contain. The class is "kernel
code that calls outside code with guarded data", and there are exactly these ways to
write such a call in safe Rust:

| Way a kernel could call outside code | Kernel A after FR3 | Kernel B (unchanged) |
|---|---|---|
| a method of a trait bound on a type parameter, or of `impl Trait` | one bound: `extend`'s `I: IntoIterator<Item = T>`; its value flows in and is given no element | `reads`' `owner: impl Into<ReadOwner>` (flows in); `with_view`'s `f` (test only, receives the counting view) |
| a `dyn` object or a function pointer | none | none |
| a path into its crate (`crate::`, `super::`) | none | `crate::inclusions::build`, which receives the view |
| an operator or a std function on elements (`==`, `contains`, `sort`, `{:?}`) | impossible without a bound on `T`: the compiler refuses it | element types are Kiln's, concrete |
| the destructor of an element | runs with that one element (already "not claimed" 3) | n/a (borrowed) |

A reviewer checks the first three rows by reading the kernel's generic parameters and
paths. The fourth is the compiler's. Nothing else exists: an unbounded `T` can only be
moved, borrowed and dropped.

### Why the count moves into the kernel

With `take_visits`, the count passed through the caller's hands: the caller could
forward part of it, rescan, and drop the rest (TAKE-discard2). Making the counter
monotonic but still read by difference leaves the same hole one line away (advance
the caller's baseline after the rescan), so that option is rejected. With a bound
counter, hiding a rescan needs a second container holding the same elements, which is
"derived data" (not claimed 1, as before), or a list bound to a throwaway counter from
the start, which loses the list's honest counts and the test seam's count with them
(not claimed 5, guarded by the exact-count tests, as before). Nothing new is left
open.

`bind` exists, instead of a constructor argument, because `WorkStack` must stay
`Default`: `Record`, `UnitLocals` and `UnitState` are built by `Default`, `mem::take`
and struct update in about 60 places. A stack counts from its first read into its own
total; the first `bind` adds that total to the counter and fixes the binding; a later
`bind`, whatever its argument, changes nothing. `ChainList` is local to `chain`, so it
is bound when made.

## Closure table (shape, what refuses it)

"Model" names a file of `265r2-rs/` whose marked lines rustc refuses with that code
(`python3 -I 265r2-rs/check.py`; last run: all as marked). "Cargo" is
`python3 -I 265r2-rs/check_cargo.py` (last run: all as expected).

| Shape (source) | What refuses it after FR3 |
|---|---|
| WA-store-push, WA-store-len: a rescan in the store's `push` / `len` (re-check 2 WA-1) | there is no store to implement: E0405, model `refused_store_names.rs`; `ChainList<Spy>` is a list *of* `Spy`: E0308, model `refused_store.rs` |
| the same rescan written through the list's API (`out.iter().any(..)` in `chain`) | counted: `wp235_mf2_chain_counts_inside_loop` (50 becomes 1,275); `265r2-rs/ok_digest.rs` reproduces re-check 2's 124,750 as *counted* |
| reading the store's field, slicing, indexing, `contains` | E0616, E0599, E0608, model `refused_store.rs` |
| keeping a borrow of, or reusing, the lent buffer | E0505, E0382, model `refused_buffer.rs` |
| the trait comes back in a re-pinned kernel (WA-store-trait) | lint clause 4: ``a kernel defines no trait``; the reviewer's parameter list (§3.3) |
| TAKE-discard, TAKE-discard2 (SF-3) | no function hands the count out: E0599, model `refused_store.rs` |
| forward, rescan, then bind to a throwaway counter | the second `bind` changes nothing; the rescan is in the first counter: `265r2-rs/ok_digest.rs` |
| lowering, setting or replacing a counter; reaching a list's total or binding | E0616, E0599, E0624, E0603, models `refused_store.rs`, `refused_store_names.rs` |
| a list bound to a throwaway counter from the start, or never bound | not claimed 5 (as before): its honest counts and its test seam's count are lost, so `wp235_mf1_*` / `wp235_mf2_*` fail |
| ROOT-table, ROOT-quoted, ROOT-inline, ROOT-dotted (SF-1) | cargo says the library's `src_path`: lint clause 6, Cargo |
| `std = { package = "evil", … }` (SF-2a) | cargo says the extern name `std`: clause 7, Cargo |
| a dependency whose `[lib] name` is `std`, no rename (new) | the same; `--no-deps` shows only `name: "evil_lib", rename: null`, Cargo |
| the impostor as an optional dependency (new) | the same, because the lint asks with `--all-features`, Cargo |
| a dependency named like a prelude name the kernel uses (`Vec`; it compiles: `265r2-rs/cargo_facts/dep_prelude`) (new) | clause 7 compares with the kernel's own identifiers, Cargo |
| `--extern std=…` in `RUSTFLAGS` or a rustflags variable (SF-2b) | tripwire, clause 8; otherwise not claimed 6 |
| `--extern` in a `.cargo/config*` of the repository (SF-2b) | tripwire, clause 5: the file is pinned by digest, another one is refused |
| cargo configuration outside the repository, `--sysroot`, a wrapper, another rustc | not claimed 6 |
| MOUNT2-A, `include!` (N-2) | a copy has other types: E0308, model `second_mount.rs`; no rule |
| an attribute outside the closed set, an inner attribute (Q4) | lint clause 4 once re-pinned; before that, clause 1 |

## Changes to WP-265 (fix round 3)

Bug class: **a meter that can be bypassed.** Standing rules: no second reader (cargo
decides what a manifest means; Kiln decides what C++ text means), no fix-up
infrastructure, Kiln is mutable and a missing or wrong record is a Kiln request, every
finding becomes a permanent non-`zz` test, guards no wider than their case. List your
own variant probes in the handback.

1. **Merge `origin/main`** into the branch. `spec/harness.md`: main's text, with the
   `metered` row, bullet and §3.3 replaced by "Spec changes" below; PR #120's
   `test-scratch` bullet stays before `### 3.3` (re-check 2, Q8).
2. **Kernel A.** Replace `crates/slip_digest/src/metered.rs` by `265r2-rs/kernel_digest.rs`,
   byte for byte. It adds `Steps` and the private `Meter`; `WorkStack` gains `bind`
   and loses `take_visits`; `clear` no longer zeroes a count; `ChainList<T>` holds a
   `Vec<T>`, is made by `with_buffer(buffer, &steps)`, gains `visits()` and returns
   the `Vec` from `finish`; `ListStore` is gone.
3. **`walk.rs`.** The nine fields of `DigestWorkCells` become `Steps`. `bump_*_steps`
   call `.add(n)`, `snapshot` calls `.get()`. Delete `reset` (a counter only grows).
   Add accessors for the four list domains: `expr()`, `stmt()`, `local()`, `chain()`,
   each `-> &Steps`. Add the field `chain_buf: std::cell::Cell<Vec<DeclId>>` to `Walk`.
4. **Call sites.** Every `X.take_visits()` that is forwarded to `bump_D_steps` becomes
   `X.bind(w.digest_work.D())`, placed *before* the reads of that site (it may stay
   where it is when the reads cannot move; `bind` is idempotent and delivers earlier
   reads). The ten sites: `expr.rs` (`walk_items`: bind once after `WorkStack::new`),
   `stmt.rs` (`children`: bind once on entry), `local.rs` (the three stacks of
   `Record` before line 725's loop and at `local_type`; `scopes` at both of its
   sites), `units.rs` (`chain`, next step).
5. **`chain`** (`units.rs`):
   - `let mut out = ChainList::with_buffer(self.chain_buf.take(), self.digest_work.chain());`
   - the loop is unchanged (`out.iter()` in the test seam, `out.len()`, `out.push(d)`);
   - after the loop: `self.count_work(out.visits());` (the copy `work_steps` keeps;
     `chain_steps` already holds them, so the `bump_chain_steps(visits)` line goes);
   - `let mut buf = out.finish(); let mut out = SmallDecls::from_slice(&buf);
     buf.clear();` and put `buf` back with `self.chain_buf.set(buf)` unless its
     capacity is over 1,024;
   - add `SmallDecls::from_slice(&[DeclId])` (inline up to 4, else spilled; the same
     representation `push` gives). Delete `impl ListStore<DeclId> for SmallDecls`.
6. **Tests that reset counters** (`order.rs:360`, `units.rs:2025`): take a snapshot
   before and subtract.
7. **The lint** (`xtask/src/lint/metered.rs`), as "Spec changes" states it:
   - delete `crate_root` and the use of `super::manifest`;
   - clause 1 becomes a public pure function of `(path, bytes)` (step 9 uses it);
   - add clause 4 (kernel syntax, only for a kernel whose pin holds) and clause 5
     (the pinned cargo configuration);
   - add `check_build(root)`: runs
     `$CARGO metadata --format-version 1 --locked --all-features` in `root` (`cargo`
     if `$CARGO` is unset), parses it with `slip_model::json`, and applies clauses 6
     and 7 through a pure function of the parsed value and the kernel table; then
     clause 8 through a pure function of `(name, value)` pairs;
   - `lint::run` stays a function of the repository's text. `cargo xtask lint` and the
     gate's `lint` step call a new `lint::run_gate(root)`: `run` plus `check_build`;
   - a test-visible entry that takes the kernel table (crate directory, module name,
     digest), so tests can pin a patched kernel.
   Re-pin kernel A in `KERNELS`. Kernel B's pin does not change.
8. **Boundary models.** Add `265r2-rs/ok_digest.rs`, `refused_store.rs`,
   `refused_store_names.rs`, `refused_buffer.rs` and `second_mount.rs` to
   `xtask/tests/metered/` (their `#[path = "kernel_digest.rs"]` is the name the
   harness already copies kernel A under). Update the existing models and `ok.rs`
   where they use `take_visits` or `ListStore`.
9. **Lint tests** as in "Tests". The kernel-edit table calls the clause-1 function on
   the patched bytes: no `Fixture`, no `lint::run`.
10. **WP file**: the FR3 handback (findings to tests, mutants with SHA-256 before and
    after, your variant probes, step counts, CI cost head against main with CPU per
    test binary, and the wall time `cargo metadata` adds to the hosted `lint` job).

**Stops.** Stop and report to the coordinator, without patching around it, if:
- S1. An exact count changes: G2/G3 (404,451 / 1,294,201 / 88,096) or any
  `wp235_mf*` or other exact-count test of `slip_digest`. FR3 moves where counts are
  kept; no site drops a count today (checked: no `continue`, `break` or `return`
  between a read and its `take_visits`), so every count must be identical. If one
  rises, name the read that today follows the last `take_visits` of its list.
- S2. Something that holds a `WorkStack` or a `Steps` must be `Send` (they hold an
  `Rc`). `Walk` already holds `Rc`s (`default_reach`), so this is not expected.
- S3. A caller needs an element of a `ChainList` or `WorkStack` uncounted, or needs
  the store to be anything but the kernel's `Vec`.
- S4. `cargo metadata --locked --all-features` cannot run in the hosted `lint` job
  (a cold registry without network), or adds more than 5 s of wall time there. The
  remedy is the job's cargo cache or a `cargo fetch --locked` before the step; it is
  not a reader of `Cargo.toml` or `Cargo.lock` in the lint.
- S5. `rust_tokens` does not give `#`, `!`, `[` and the attribute's first identifier
  as separate adjacent tokens.
- S6. `xtask --test lint` stays above 1.5 times main after step 9, or a digest
  benchmark or `slip_digest --lib` CPU grows by more than 3%.
- S7. Kernel A needs a line `265r2-rs/kernel_digest.rs` does not have. Say which and why;
  do not add a bounded parameter, a trait, or a path into the crate.

## Spec changes

`spec/harness.md` §3, the table row:

```
| `metered` | The kernels behind the digest and inclusion cost meters are the reviewed ones and are what their crates compile (WP-235, WP-265, §3.3): each file of the table `KERNELS` of `xtask/src/lint/metered.rs` has its pinned BLAKE3 digest, carries only the attributes §3.3 lists and defines no trait; its crate's `src/lib.rs` mounts it with one bare `mod <name>;`; no `.rs` file under `crates/` or `xtask/` holds an `extern crate` item; the repository's cargo configuration is the pinned one. In the gate, cargo is asked: the kernel crate's library root is its `src/lib.rs`, and none of its extern names is `std`, `core`, `alloc` or an identifier of its kernel. |
```

`spec/harness.md` §3.2, the bullet:

```
- **`metered`.** `KERNELS` lists, for each kernel, its crate directory, its
  module name and the BLAKE3 digest of its file `<crate>/src/<name>.rs`
  (`slip_digest` / `metered`, `slip_kiln` / `metered_record`). `CONFIGS`
  lists the repository's cargo configuration files with their digests
  (`.cargo/config.toml`). Rust files are tokenised with the textual Rust
  tokeniser; the lint matches adjacent tokens only. It reads no manifest:
  what a `Cargo.toml` means is asked of cargo (clauses 6 and 7).
  For each kernel whose `<crate>/src/lib.rs` is listed in the repository:
  1. the kernel file is listed and the digest of its bytes is the pinned
     one (else, without a line, ``kernel file missing`` or ``kernel
     changed: BLAKE3 <got>, pinned <want>; review it against
     spec/harness.md §3.3 and re-pin``);
  2. in `lib.rs`, the tokens `mod <name>` occur exactly once, are followed
     by `;`, are inside no `{`, `(` or `[`, and the token before `mod` is
     `;` or `}` (else ``mounts `<name>` <n> times``, or at its line ``the
     kernel `<name>` is mounted by one bare `mod <name>;` ``);
  4. if clause 1 holds, in the kernel file: each `#` is followed by `[`
     and then by one of `inline`, `allow`, `expect`, `doc`, `cfg` (else,
     at its line, ``a kernel has no inner attribute`` or ``a kernel does
     not carry the attribute `<name>` ``); and the token `trait` does not
     occur (``a kernel defines no trait``).
  Independently of the table:
  3. in every listed `.rs` file under `crates/` or `xtask/`, the token
     `extern` directly followed by `crate` is a violation at its line
     (``an `extern crate` item can rename a crate root under a kernel``);
  5. every listed file named `config` or `config.toml` in a directory
     named `.cargo` is in `CONFIGS` (else ``an unpinned cargo
     configuration file``) and has its pinned digest (else ``cargo
     configuration changed: BLAKE3 <got>, pinned <want>; check that it
     gives rustc no flags (spec/harness.md §3.3) and re-pin``).
  A kernel whose `lib.rs` is not listed is skipped: its crate is absent.
  `cargo xtask lint` and the gate's `lint` step then ask cargo, once:
  `cargo metadata --format-version 1 --locked --all-features` in the
  repository root (a failure is the violation ``cargo metadata failed:
  <first line of its error>`` at `Cargo.toml`). For each kernel, at
  `<crate>/Cargo.toml`:
  6. the package whose `manifest_path` is that file exists (else ``cargo
     lists no package here``) and has exactly one target whose `kind` has
     none of `bin`, `example`, `test`, `bench`, `custom-build`, and that
     target's `src_path` is the manifest's directory followed by
     `src/lib.rs` (else ``cargo compiles `<src_path>` as the crate root;
     a kernel's crate root is `src/lib.rs` ``);
  7. no `name` in the `deps` of the package's node of `resolve.nodes` (the
     extern names cargo gives the crate, dependencies of every kind and
     feature) is `std`, `core`, `alloc` or the text of a token of the
     kernel file (else ``cargo gives the crate the extern name `<name>`,
     which the kernel `<name>.rs` uses``).
  And, at `Cargo.toml`:
  8. no environment variable named `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`,
     `CARGO_BUILD_RUSTFLAGS` or `CARGO_TARGET_<…>_RUSTFLAGS` contains
     `--extern` (else ``the environment variable `<NAME>` passes
     `--extern` to rustc``).
  Clauses 5 and 8 are tripwires for two routes that were shown, not a
  proof about the toolchain (§3.3, not claimed 6). The fixture tests of
  this section run clauses 1 to 5 only.
```

`spec/harness.md` §3.3, the whole section:

```
### 3.3 Metered kernels

A cost guard counts steps instead of time (§1). The count is sound only
if every read of the guarded data is counted. The guarded data therefore
sits in the private fields of types defined in two kernel files, and
Rust's privacy rules refuse a read written anywhere else.

| Kernel | Guarded data | Counted reads | Counted into | Ends the metering |
|---|---|---|---|---|
| `crates/slip_digest/src/metered.rs` | the elements of a `WorkStack` and of a `ChainList`, each kept in a `Vec` the kernel owns | `pop`, and each element a `WorkIter` yields | the `Steps` the list is bound to | `into_vec`, `finish` |
| `crates/slip_kiln/src/metered_record.rs` | the `PpRecord` given to `Inclusions::from_record` | each element a `MeteredIter` yields, each `get` and index, each call of a scalar accessor | a counter local to `from_record_counted` | nothing |

`Inclusions::from_record` and `from_record_counted` are defined in the
second kernel. They are the only functions that hold the record beside
its view, and they pass the view alone to `inclusions::build`.

A `Steps` is a counter that only grows: it has `add` and `get`, and no
reset. A `ChainList` is bound to a `Steps` when it is made. A `WorkStack`
counts from its first read and is bound by its first `bind`, which adds
what it counted so far; a later `bind` changes nothing. Once a list is
bound, each counted read is in its counter at once. No function hands a
count to the caller to forward.

**The claim.** In a tree that compiles and passes `metered`, built by the
gate's toolchain: code outside a kernel obtains an element of the guarded
data only from a kernel function; each element so obtained adds one step
to the list's counter (to the record view's counter); and a kernel passes
guarded data to no code outside itself other than the listed "ends the
metering" results.

**The caller's part (not proven; the exact-count tests guard it).**
- It binds each list to the counter of its domain. A list bound to
  another counter, or never bound, loses all of its counts together: the
  honest ones and those of its test seam.
- It reports the counters unaltered (`DigestWorkCells::snapshot`,
  `from_record_counted`'s result), and keeps `work_steps` in step with
  `ChainList::visits`.

**Not claimed.** (1) Loops over data the caller derived from counted
reads, a second list holding the same elements included: each such loop
that a cost guard names counts inside the loop (WP-235 MF-2). (2) Work a
caller does on its record before the call. (3) Lists inside one element,
and what an element's destructor does. (4) A record the build obtains
otherwise than as its argument. (5) A crate that does not use the kernel,
or a copy of a kernel (a second mount by `#[path]`, an `include!`, a
pasted file): a copy is another module with other types and gives no
access to the kernel's lists. The exact-count tests of §Tests guard (5).
(6) The toolchain and its configuration: rustc and its flags, the
sysroot, a wrapper, cargo configuration outside the repository. They are
the gate's (§2), not the tree's. `metered` trips on the two routes that
were shown (clauses 5 and 8) and proves nothing further about them.
(7) What a Kiln accessor costs inside Kiln: the meter charges one step
for a call.

**Kernel rules.** A kernel file:
- gives every field of every type no visibility modifier;
- hands out guarded data only through a function that counts each
  element, or through a listed "ends the metering" function;
- passes guarded data, or a reference to it or to what holds it, to no
  code outside the file. So it defines no trait; it has no `dyn` type and
  no function-pointer type; and its bounded type parameters and
  `impl Trait` parameters are exactly these three, none of which is given
  guarded data: `I: IntoIterator<Item = T>` of `WorkStack::extend` (its
  value flows in), `impl Into<ReadOwner>` of `MeteredRecord::reads` (the
  same), and `impl FnOnce(MeteredRecord<'_>) -> R` of `with_view` (it
  receives the counting view). Every other type parameter is unbounded,
  so the compiler lets the kernel call nothing of that type's.
  `metered.rs` has no path into its crate; `metered_record.rs` calls into
  its crate only `inclusions::build`, with the view;
- implements for its types only `Default`, `Clone` and `Copy` (views),
  `Iterator` with `next` alone, `IntoIterator` into its own metered
  iterator, and `Index<usize>` with `Output = T`;
- gives `Steps` no function that lowers, sets or replaces a count, and
  gives a bound list no function that changes its binding;
- calls no bang macro and has no `derive`;
- carries only these attributes: `#[inline]`; `#[allow(…)]` or
  `#[expect(…)]` with a `reason`; `#[doc(hidden)]`; `#[cfg(test)]`, on
  `with_view` alone. It has no inner attribute;
- names std through `::std::`, and uses no identifier that is an extern
  name of its crate;
- in `metered_record.rs`, builds a `MeteredRecord` only in
  `from_record_counted` and `with_view`, and gives each accessor exactly
  one call on the record.

A change to a kernel, to `KERNELS` or to `CONFIGS` is reviewed against
these rules by an independent reviewer before it merges, whatever the
package's trusted-base line says. The lint checks the attribute names and
the absence of `trait` (clause 4); the rest is the reviewer's.
```

`spec/harness.md` `## Tests`: replace the `metered` sentences by the names of the next
section.

## Tests

All permanent, none `zz`. Each finding of re-check 2 has a row under "Mutants".

**`xtask/tests/metered_boundary.rs`** (models in `xtask/tests/metered/`, from `265r2-rs/`)
- `wp265_the_store_and_the_count_stay_in_kernel_a` (new): `refused_store.rs`,
  `refused_store_names.rs`, `refused_buffer.rs`. rustc's `(file, line, code)` set
  equals the `//~` marks (WA-1, SF-3).
- `wp265_a_copy_of_a_kernel_is_another_module` (new): `second_mount.rs` (N-2).
- `wp265_counted_spellings_compile_and_count` (extended): also builds and runs
  `ok_digest.rs` with `-D warnings`. Its assertions: the WA-1 rescan through `iter`
  costs 124,750 at n = 500; `len` costs 0; reads before `bind` arrive at `bind`; a
  second `bind` changes nothing and its counter stays 0; an iterator made before the
  binding counts into it; `clear` keeps binding and count.
- `wp265_cargo_states_the_crate_root_and_the_extern_names` (new). The test writes the
  workspace of `265r2-rs/cargo_facts/` (its manifests, lock file and one-line sources, held
  as constants in the test file; no `Cargo.toml` is committed under `xtask/tests/`)
  into its scratch directory, runs the lint's cargo call once, and applies clauses 6
  and 7 to each member as if it were a kernel crate whose kernel file is the
  committed kernel A (its tokens include `std`, `Vec` and `Cell`). Expected, exactly: `ok` nothing; `root_table`, `root_quoted`,
  `root_inline`, `root_dotted` clause 6; `dep_rename`, `dep_libname`, `dep_optional`
  clause 7 with `std`; `dep_prelude` clause 7 with `Vec`.
- Unchanged: the other five tests and their models.

**`xtask/tests/lint.rs`**
- `s3_metered` (amended): the `[lib] path` fixture line is deleted (cargo answers
  now). Added, each with its exact violation list: `.cargo/config.toml` with the
  pinned bytes (nothing); one changed byte; a second file `crates/x/.cargo/config`;
  a file named `config.toml` outside a `.cargo` directory (nothing).
- `s3_metered_kernel_syntax` (new), through the entry that takes a kernel table, each
  kernel patched and pinned to its patched digest: `#[derive(Clone)]`,
  `#[cfg_attr(test, allow(unused))]`, `#[path = "x.rs"]`, `#![allow(unused)]`, each
  one violation at its line; `pub(crate) trait ListStore<T> { … }` (WA-store-trait),
  one violation; the committed kernels, nothing; and the same patches under the
  committed pins give `kernel changed` alone.
- `s3_metered_gate_asks_cargo` (new): a fixture that is a two-member cargo workspace
  (`crates/slip_digest`, `crates/slip_kiln`, kernels and mounts as committed, stand-in
  sources otherwise) with `lib.path = "src/zz_lib.rs"` in `crates/slip_digest`.
  `lint::run` reports nothing for `metered`; `lint::run_gate` reports clause 6.
- `s3_metered_rustflags` (new, pure): `-C link-arg=-fuse-ld=lld` in `RUSTFLAGS`
  (nothing); `--extern std=/x/libevil.rlib` in each of the four variable forms,
  `CARGO_ENCODED_RUSTFLAGS` with its `0x1f` separators included; `--extern` in a
  variable of another name (nothing).
- `s3_metered_kernel_edits_are_refused` (amended): each row asserts the patch applied
  and that the clause-1 function, on the patched bytes, gives exactly `kernel
  changed`. Rows that named `ListStore`, `take_visits` or `visits` are re-anchored on
  the new kernel A text; add rows `WA-store-trait` (the trait and a generic
  `ChainList<L>` back), `SF-3-take` (`take_visits` back on `WorkStack`), `SF-3-reset`
  (`Steps::reset`), `SF-3-rebind` (`bind` replaces the binding).
- `s3_metered_mount_variants`, `s3_swallowed_result_parse_observer_with_pre`: unchanged.

**`crates/slip_digest`**: the `wp235_mf1_*` / `wp235_mf2_*` exact-count tests and
`rules::wp180_fr3_from_record_is_not_quadratic_g2_g3`, unchanged in what they assert.
**`crates/slip_kiln`**: unchanged.

**Mutants that must die** (handback: SHA-256 before and after, the killing test or
build error):

| Mutant | Killed by |
|---|---|
| WA-store-push, WA-store-len (re-check 2), as written | no site: the impl is gone. Their model is `refused_store_names.rs` (E0405) |
| WA-chain-rescan: the same rescan through `out.iter()` in `chain`'s loop | `wp235_mf2_chain_counts_inside_loop` |
| WA-store-trait: the trait back in kernel A, pin updated | `cargo xtask lint` (clause 4); `s3_metered_kernel_syntax` |
| TAKE-discard2 (re-check 2), as written | the build: E0599 |
| BIND-late: in `chain`, after the list is made, bind a `Steps::new()` and rescan | `wp235_mf2_chain_counts_inside_loop` (the rescan is counted) |
| BIND-first: `ChainList::with_buffer(buf, &Steps::new())` in `chain` | `wp235_mf2_chain_counts_inside_loop` (the seam's count is lost) |
| NO-bind: a `bind` line deleted in `expr.rs`, `stmt.rs`, `local.rs` (one mutant each) | the `wp235_mf1_*` test of that walk |
| K-count: `Meter::count` stops adding to the bound counter, pin updated | `wp235_mf1_*`, `wp235_mf2_*` |
| K-rebind: `bind` replaces the binding, pin updated | `wp265_counted_spellings_compile_and_count` (`ok_digest.rs`) |
| ROOT-quoted, ROOT-inline, ROOT-dotted (re-check 2) in `crates/slip_digest/Cargo.toml` | `cargo xtask lint` (clause 6); the cargo test above |
| STD-rename, STD-libname (new), STD-optional (new), in `crates/slip_kiln/Cargo.toml` | `cargo xtask lint` (clause 7); the cargo test above |
| M-root, M-extern-names: clause 6 or 7 dropped | `wp265_cargo_states_the_crate_root_and_the_extern_names` |
| M-gate: `cargo xtask lint` calls `run`, not `run_gate` | `s3_metered_gate_asks_cargo` |
| M-all-features: the cargo call loses `--all-features` | the cargo test (`dep_optional`) |
| M-syntax, M-config, M-flags: clause 4, 5 or 8 dropped | `s3_metered_kernel_syntax`, `s3_metered`, `s3_metered_rustflags` |
| MOUNT2-A (re-check 2) | compiles and gains nothing, by design; `second_mount.rs` is its record |
| the 21 mutants of the FR2 handback | as in FR2 |

## Kiln requests

- **K-2 (new, from N-1): `PpRecord::inclusion_of` is documented O(log n) and is not.**
  `kiln_pp/src/record.rs` (Kiln `07530ba1e`), `inclusion_of`: after the
  `partition_point` miss it calls `image_of_file`, which is
  `self.images.iter().rposition(|m| m.files.contains(&f))`: linear in the images
  times the files of each. Slip charges one step for the call (§3.3, not claimed 7),
  so a caller that asks once per directive about a file of an image is quadratic and
  no cost guard of Slip's sees it. Asked: an index from file to image built with the
  record, so the miss path is O(log n) or O(1), and a test with many images; or, if
  Kiln prefers, the documented bound corrected and a note of which input is linear.
  Reproduction: read the function. No Slip repository access is needed.
- **K-1 (265r, unchanged): `PpRecord::audit_reads`** (Kiln WP-4489). Still wanted, not
  blocking. With this note it becomes the backstop for "not claimed 4" on the tested
  path.
- **Carried, unchanged:** `FrontEndReport::thread_cpu`.
- Nothing else. No Kiln record is missing for FR3.

For the coordinator, outside WP-265: `xtask/src/lint/manifest.rs` (the TOML line
reader) still serves the `crates` lints and `demo.rs`. The same answer applies there
(`cargo metadata` states dependencies and members). That is its own small package.

## Cost

| Item | main | FR2 head | FR3 target | How |
|---|---|---|---|---|
| `xtask --test lint` | 0.18 CPU-s | 0.55 to 0.70 | at most 0.27 (1.5 times main) | the 57-row table hashes bytes and builds no fixture; three small new tests, one of which runs cargo once on a two-member workspace |
| `xtask --test metered_boundary` | none | 1.4 to 1.65 | about 2.5 | five more rustc runs (measured here: 0.7 CPU-s for the five, one linked) and one `cargo metadata` on twelve one-line crates (measured: 0.1 CPU-s for two calls) |
| `cargo xtask lint` step | | | plus about 0.2 CPU-s | one `cargo metadata --locked --all-features` on the real workspace (measured here: 0.2 CPU-s, 1.1 s wall on the workspace mount) |
| `slip_digest` | | | within noise | one `Option` test and one more add per counted read; a `WorkStack` grows from 32 to 40 bytes; `chain` allocates nothing for chains of up to 4 once its buffer is warm, as today |

The handback reports the measured values, CPU and wall, head against main.

## Convergence

**Recommendation: land FR3 as above, then stop treating "the meter can be bypassed"
as an open-ended class. Judge the unit against the claim of §3.3 as now written.**

The three rounds were not one problem. Each moved to a different layer:

| Round | Layer | Is the set of spellings closed? |
|---|---|---|
| reviews 0 and 1 | tokens standing in for types | no; fixed by moving to types (265r) |
| re-check 2, WA-1 | types: a kernel calling out with its data | **yes**: the table under "Why the store was a hole" is exhaustive for safe Rust, and the compiler enforces its last row |
| re-check 2, SF-3 | who holds the count | yes, once the kernel holds it: what is left is "which counter" and "derived data", both already named |
| re-check 2, SF-1 and SF-2 | the build graph | **no**: manifests are closed if cargo is asked (done here), but flags, sysroot, wrappers, the compiler binary and configuration outside the repository are not a set a lint in the tree can enumerate |

So the type-level claim converges with this round, and I expect re-check 3 to find
kernel A closed the way re-check 2 found kernel B closed. The build-graph claim does
not converge, for the same reason the token lint did not: it tries to prove from
inside the tree a property decided outside it. This note does not chase it. It asks
cargo for what cargo decides, and moves the rest to "not claimed 6".

It also helps to say what the meter is for. It makes cost guards deterministic, so
that a quadratic loop written *by accident* (a `contains` in a loop, a rescan through
the list's natural API, a store that dedups on `push`) fails a test. Privacy plus
parametricity gives that, cheaply and for good. An author who *wants* to hide a
rescan has always had a one-line way that no boundary can see: copy the elements
into a plain `Vec` (not claimed 1). Redirecting `std`, or re-pinning an edited
kernel, is harder than that line and buys nothing more. Guards against a deliberate
author are review (the pin forces one) and the differential backstops (the
exact-count tests, K-1's `audit_reads`, the CPU backstop), not more boundary.

Concretely, for the operator:
1. Keep the proven boundary for C1 (both kernels). It is small, it is the compiler's,
   and after FR3 its rule can be checked by reading two files.
2. Treat the build side as the gate's configuration, reviewed like the workflow file,
   with the two tripwires and no further rounds. A finding that needs a changed
   toolchain, flag, wrapper or outside configuration is not a WA of this unit.
3. For re-check 3 and any later review of the meter, a finding is in the class only
   if, in a tree that compiles and passes `metered` under the gate's toolchain, code
   outside a kernel obtains a guarded element without a step in the bound counter.
   Derived copies, a wrong or missing binding, an altered report, a re-pinned kernel
   and anything under "not claimed" go to the guard that owns them (a cost-guard
   coverage finding, or the pin's review).
4. If re-check 3 still finds a WA *inside that definition*, the retreat is: delete
   the lint's clauses 4 to 8 and the build claims, keep the kernels and the pin as a
   documented, measured limit ("the natural API counts"), and rely on the exact-count
   tests plus K-1. I do not expect to need it.

## Proof directory

- `265r2-rs/kernel_digest.rs`: kernel A for FR3, complete.
- `265r2-rs/check.py` (`python3 -I check.py` in `265r2-rs/`, rustc 1.95.0 on `PATH`): `ok_digest.rs`
  clean with `chain steps 124750 expr steps 18`; `refused_store.rs` (16 errors),
  `refused_store_names.rs` (2), `refused_buffer.rs` (2), `second_mount.rs` (3), all
  refused exactly as marked.
- `265r2-rs/check_cargo.py` and `265r2-rs/cargo_facts/` (cargo on `PATH`): the nine manifest shapes,
  cargo's answer for each, and what `--no-deps` and default features miss. The
  workspace also builds, which is the proof that `dep_rename`, `dep_libname` and
  `dep_prelude` really redirect the names.
