# Design 261: attributes on namespace openings in a split namespace's view units

2026-12-03. Designer: Fable. This note is the design for WP-261.
Proofs: `cxx/` beside this note, checked with `/usr/bin/clang++-19` (`cxx/clang.sh`, output in `cxx/clang.txt`).
Slip's behaviour today: `cxx/run.sh` with the existing binary `/build/slip-helper/target-merge-251/debug/slip` (no cargo), output in `cxx/today.txt`.

## 0. The decision in five lines

1. **WP-140's ruling stands: one digest per namespace, shared by its view units.** `view_units` does not change. A digest per view is still wrong (inline, deprecation and `abi_tag` are facts of the namespace).
2. **The defect is in what that one digest holds.** It holds the attribute lists of every opening, grouped per opening. `visibility` and `type_visibility` are not facts of the namespace at all: they apply to the declarations of their own block, and those declarations' units already write them (row `enclosing` item 3, WP-113). The copy in the namespace unit is redundant, and it is the whole cause of r5, r6, r1 and r2.
3. **Fix: a namespace's attribute part is written by class** (§2): opening-scoped kinds are left out; availability kinds are a set; everything else keeps today's per-opening groups, each now marked "first opening or not".
4. **A false acceptance found on the way** (w03): moving an `abi_tag` from a reopening to the first opening changes mangling, and verifies today. The "first" mark closes it.
5. **Kiln:** nothing blocks WP-261. Two requests: K1 (expose the namespace visibility walk, so that `enclosing.rs` stops emulating it) and K3 (a defect: Kiln keeps `[[maybe_unused]]`, `unused`, `nodiscard`, `weak` on a namespace; clang drops them).

## 1. Classification

"Per opening" means: the attribute's effect is confined to the declarations written in that block. "Per namespace" means: it is a fact of the entity, whichever opening wrote it.

| Attribute on a namespace opening | clang 19 | Scope | What it affects | Proof |
|---|---|---|---|---|
| `visibility` (GNU, `[[gnu::visibility]]`, through `_GLIBCXX_VISIBILITY`, `_LIBCPP_…`) | accepted | **per opening** | symbol visibility of the declarations in that block (nested openings without their own attribute included); it also suspends `#pragma GCC visibility` in its body. Nothing of the namespace entity. | `e1`, `e7`, probes w01, w02, w09, w11 |
| `type_visibility` | accepted | **per opening** | the type visibility (vtable, RTTI) of the classes in that block | `e1` (`n::U`), probe w10 |
| `abi_tag` on an inline, named namespace | accepted | **per namespace, read from the first opening only** | mangling of members: the tags are never written in a name; they count as "already used" and suppress the implicit tag a function or variable takes from its type. A tag on a reopening is read by nothing. | `e2`, `e8`, probes w03, w04, t04 |
| `abi_tag` on a non-inline or unnamed namespace | ignored, warning | none | nothing. Kiln attaches no node (`deprecated.rs:291-307`). | `e2` (`c`) |
| `[[deprecated]]`, `__attribute__((deprecated))`, `[[gnu::deprecated]]` | accepted (ignored on an unnamed namespace) | **per namespace**, diagnostics only | a warning where the namespace is named (qualifier, using-directive, alias target). clang warns iff the latest opening before the use has it; no codegen, no binding. | `e4`, probes w05, t05 |
| `unavailable`, `availability` | accepted | **per namespace** | as `deprecated`, but `unavailable` is an error at a use (the image then does not parse: `not_parsed`, seen with the Slip binary) | `e5_accepted.cpp` |
| `annotate`, `[[clang::annotate]]`, C++26 annotations | accepted | per namespace as far as anything reads it (tools, reflection); no codegen | nothing clang generates | `e5_accepted.cpp` |
| Other `[[gnu::…]]` / GNU attributes (`unused`, `weak`, `used`, `nodebug`, `internal_linkage`, `warn_unused`, …), `[[maybe_unused]]`, `[[nodiscard]]` | ignored, warning "only applies to …" | none | nothing | `e5_accepted.cpp` |
| `section`, two different `visibility` on one opening | **error** | — | — | `e5_errors.cpp` |
| Unknown or vendor attributes (`[[vendor::thing]]`, `__attribute__((unknown_thing))`) | ignored, warning | none | nothing. Kiln attaches no node (the split verifies today). | `e5_accepted.cpp` |
| `__declspec(…)` | **not in the grammar** of a namespace-definition, with `-fdeclspec` or an MSVC target | — | — | `e5_errors.cpp` |
| Attributes reached through macros | — | the class of the attribute the macro expands to | Nothing reads the spelling: the digest sees Kiln's attribute nodes, made after preprocessing. `_GLIBCXX_VISIBILITY(default)` is a `VISIBILITY` node. | probes s-r1, s-r2 |

Two facts that change the outcome, both checked:

- **`visibility` is the opening's own.** `e1`: `n::f` and `n::S`'s vtable in the hidden opening are `HIDDEN`; `n::g` and `n::T` in a plain reopening of the same namespace are `DEFAULT`; an undefined reference takes its own opening's (`UND HIDDEN` / `UND DEFAULT`).
- **`abi_tag` is anchored at the first opening.** `e2`: `a::v1` (tag on the first opening) gives `_ZN1a2v11fEv` and, in a plain reopening, `_ZN1a2v11gEv`; `b::v1` (tag only on a reopening) gives `_ZN1b2v11fB2T1Ev` and `_ZN1b2v11gB2T1Ev`. Kiln's mangler agrees (`kiln_abi/src/mangle.rs` `write_abi_tags`: "Only the first definition's tags count").

## 2. The digest rule

### 2.1 Where each class is digested

**Should the per-declaration effect be digested on the declarations rather than on the opening? Yes, and it already is.** Row `enclosing` item 3 (`digest-kinds.md` §1.7, `enclosing.rs`) writes, for every unit at namespace scope, the visibility pair its enclosing openings give it. A declaration's own implicit `VISIBILITY` node (from `#pragma GCC visibility`) is in its own attribute list.

The namespace's unit therefore writes its attributes by class. This replaces `attrs` (§10.1) for a declaration of kind `Namespace`; the chain is `Walk::redecls` of the namespace, first opening first.

```
namespace attrs :=
  avail : count, then each distinct node of kinds DEPRECATED, UNAVAILABLE, AVAILABILITY
          found on any opening, as `record AttrNode`, sorted by its encoded bytes
  rest  : count of openings whose list of remaining nodes is not empty; for each, in chain order:
            bool   this opening is the namespace's first declaration (`Ast::first`)
            count, then its remaining nodes as `record AttrNode`, in stored order
  annotations : as today (one list over the chain, §10.5)
```

- **O, opening-scoped: `VISIBILITY`, `TYPE_VISIBILITY`.** Not written. Still checked (`attr_ids`, `node_cause`): a malformed node makes the namespace's unit indeterminate, as today.
- **A, availability: `DEPRECATED`, `UNAVAILABLE`, `AVAILABILITY`.** A set over all openings. Each node is written to a scratch stream; equal encodings are one; the encodings are sorted. A cause raised while writing a scratch node goes to the unit.
- **W, everything else Kiln attaches** (`ABI_TAG`, `ANNOTATE`, and any kind added later): today's groups, each preceded by the `first` bit. No kind is ever added to O or A without a design: W is the default, and W can only reject.
- The `inline` bit stays as it is: set if any opening says `inline`.
- The fast path (no opening has attributes or annotations) writes the empty form `[0, 0, 0]`; the debug check against the slow path stays.

`view_units` is unchanged: a view unit is a copy of the own unit with the view's key.

### 2.2 Why (a) holds

In a split, the pre-image has one namespace `N` (dependency openings and owned openings). The post-image has `N` (dependency openings) and `M` (the moved openings), and the rules key `M` as `N`. Verify passes iff the two post units have the pre unit's digest. With the rule above that is:

- inline: `N` pre, `N` post and `M` agree;
- availability: the three sets are equal;
- W: the three group lists are equal, first marks included.

| Shape | Today | With this design |
|---|---|---|
| r5 = t01 (read-only opening `visibility("default")`, owned opening plain) | `added legacy` | verified: no namespace unit holds the node; `mine` and `abs2` have the pairs they had |
| r6 = t02 (both openings) | `changed legacy` | verified |
| r1 (libstdc++ `<initializer_list>`, `relocate std => :: acme`) | `added std` | verified |
| r2, q07s (`<compare>`) | `added std` + 4 known indeterminates | the 4 known indeterminates only (they are not this package's) |
| t03 (owned opening `visibility("hidden")` kept on the move; the fixture `views/visibility-owned-opening`) | `changed legacy` (WP-140's stated limit) | verified; the limit is lifted |
| t05 (dependency and owned opening both `[[deprecated("old")]]`, kept on the move) | `changed legacy` | verified |
| t04 (tagged inline namespace split, tag written on the moved part's first opening) | verified | verified |

Evidence for r1 and r2 without building: `cxx/shadow-novis/` is libstdc++'s `c++config.h` with `_GLIBCXX_HAVE_ATTRIBUTE_VISIBILITY 0`. With `-I shadow-novis` today's binary gives `verified` for r1 and only the four indeterminates for r2 (`cxx/today.txt`). The attribute is the only cause.

### 2.3 Why (b) holds

| Wrong image | What clang 19 shows | What rejects it under this design |
|---|---|---|
| w01: owned opening's `visibility("hidden")` dropped on the move | `mine`, `S::v`, `S`'s vtable and RTTI go `HIDDEN` → `DEFAULT` | `changed legacy::mine()`, `changed legacy::S` (row `enclosing`) |
| w02: the attribute moves between two owned openings | `mine` `HIDDEN` → `DEFAULT`, `other` the reverse | `changed legacy::mine()`, `changed legacy::other()`. **The namespace's attribute list is the same in both images today, so today's verdict already rests on the members alone.** |
| w09: the same over every kind of member | 21 symbols change visibility | 16 units change, covering each symbol's owner (`cxx/today.txt`) |
| w10: `type_visibility` swapped | `C`'s vtable and RTTI, `lam` | `changed legacy::C`, `legacy::lam` and others |
| w11: the attribute on the outer opening, members in a nested namespace | `in::mine`, `in::other` | both `changed` |
| w08: the moved opening gains `visibility("default")` under `#pragma GCC visibility push(hidden)` | `mine` `HIDDEN` → `DEFAULT` | `changed legacy::mine()` |
| w03: `abi_tag` moves from a reopening to the first opening | `_ZN1b2v11fB2T1Ev` → `_ZN1b2v11fEv` | the `first` bit: `changed b::v1`. **Verifies today: a false acceptance.** |
| w04: the moved part of a tagged inline namespace loses the tag | `_ZN6legacy2v14mineEv` → `_ZN4acme2v14mineB2T1Ev` | `added legacy::v1` (W lists differ), as today |
| w05: the moved opening loses `[[deprecated]]` | one warning fewer | availability sets differ: `changed legacy` |
| w06: the moved part of an inline namespace is reopened plain | `u()` binds `mine(long)` instead of `v1::mine(int)` | `changed u()`, `added legacy::v1`, as today |

The soundness argument for class O: every effect clang 19 gives a namespace opening's `visibility` or `type_visibility` is (i) the visibility of symbols owned by declarations lexically in that block, or (ii) the suspension of `#pragma GCC visibility`, which shows as the presence or absence of an implicit `VISIBILITY` node on those same declarations. (i) is row `enclosing` item 3 of each such unit; (ii) is the declaration's own list. A namespace has no symbol. w02, w09, w10 and w11 hold the namespace's list constant and show the members alone reject.

### 2.4 Stated limits (all fail closed)

- **A deprecation on only one side of a split is a difference**, in either direction (dependency deprecated and owned plain, or the reverse). clang's own rule (the latest opening at each use) is a fact of each use's place, which no unit holds; Slip promises the set of availability attributes of the namespace each member is in, not each warning. The way through is to write the attribute on the moved opening (t05).
- **A W attribute on a dependency's opening rejects a split** unless the moved part's openings carry the same groups. For `abi_tag` that is right (w04). For `annotate` it is conservative.
- **A tag written only on a reopening** (inert in clang) still has to match by position.

## 3. Kiln records

| Part | Kiln record read | Status |
|---|---|---|
| Which nodes an opening has | `AttrArena::of_decl(opening)`, per opening, no merging (`act_on_namespace_attrs`) | there |
| Which opening is first | `Ast::first` | there |
| The chain | `Ast::redecls_of` through `Walk::redecls` | there |
| Inline | `NamespaceData::INLINE` per opening | there |
| The visibility an opening gives a declaration | **`enclosing.rs` walks it itself** (`opening`, `written`, `walk`): which opening a qualified declaration belongs to, the pattern of an instantiated friend, outward through lexical contexts. Kiln has the same walk since WP-3851 (`kiln_ast::visibility`, `ns_lv`, `parent_ctx`, `written_ns`), private. | **K1** |
| The effective tags of a namespace | not needed: the `first` bit is a chain fact, and equal W lists imply equal first-opening tags | none |

`enclosing.rs`'s walk is pre-existing emulation of semantics Kiln implements (the finding class "fix-up infrastructure"). This design makes that row the only carrier of an opening's visibility, so it must become a Kiln read. It does not block WP-261: the row is landed, its fixtures are clang-checked (`rules/enclosing/`), and w02/w09/w10/w11 show it catching every case here. No guess is introduced.

**Fail-closed answers, all existing and kept:** a declaration with no opening found is indeterminate (`enclosing/opening`); declarations of one entity whose pairs differ are indeterminate (`visibility_by_use`); a visibility word outside 0–2 is indeterminate (`enclosing/visibility`). No new refusal is needed.

## 4. Variant classes: other facts of a namespace folded across views

Bug class: a digest unit built from more openings than the view it stands for (and its mirror: a fact anchored to one opening written without its anchor).

| # | Fact | Scope | Probe (`cxx/probes/`, rule `relocate legacy => :: acme`) | Expected | Today |
|---|---|---|---|---|---|
| V1 | `inline` | per namespace (any opening) | w06-inline-lost / t06-inline-kept | reject / verify | as expected |
| V2 | linkage-specification around the opening | per declaration (key parent `c_linkage`, `LinkageLang`) | w07-extern-c-lost / t07-extern-c-kept | reject / verify | as expected |
| V3 | `export` of an opening | members: per declaration (linkage). The namespace's **name**: per namespace (exported if any opening is) | `cxx/modules/v3_pre.cppm`, `v3_post_wrong.cppm`, `v3_post_right.cppm` with the importers `v3_use_*.cpp`: the wrong post compiles alone and breaks the importer | reject / verify | **not run** (needs a module compile database). If the wrong post verifies: a namespace unit holds no `export` fact; ask Kiln whether a namespace is exported (K-export, shape in §6) and write it as a bit. Until then a namespace with an opening under `export` whose image differs is refused as indeterminate (`namespace/export`). |
| V4 | `abi_tag` anchored at the first opening | per namespace, first opening | w03-abi-tag-first | reject | **verified: false acceptance**; fixed by the `first` bit |
| V5 | `#pragma GCC visibility` around an opening, and its suspension by an attributed opening | per declaration | w08-pragma-vis-suspended / t08-pragma-vis-kept | reject / verify | as expected (w08 also says `added legacy` today; after: `changed legacy::mine()` only) |
| V6 | availability attributes on both parts | per namespace, a set | t05-deprecated-kept / w05-deprecated-lost | verify / reject | t05 `changed legacy`: false rejection; fixed by the set |
| V7 | attributes clang drops and Kiln keeps | none | k01-ignored-attrs (`[[maybe_unused]]`, `unused`; `nodiscard` and `weak` the same) | verify | `added legacy`: false rejection; **K3** |
| V8 | an attribute on an enclosing opening | per opening, inherited by nested blocks | w11-hidden-outer-swapped | reject | as expected |
| V9 | `#pragma clang attribute … apply_to = namespace` | the class of the attribute applied | `cxx/e8_pragma_attribute.cpp` (the pragma's `abi_tag` on a first opening removes `B2T1`) | the nodes are stored as written (`pragma_attr.rs`), so the rule of §2 applies; one digest test | not run |
| V10 | compiler-implicit openings | WP-251 | q02a, q01w (N2) | as WP-251 | covered by N2 |

## 5. Tests (permanent, none `zz`)

Sources are the probe directories named; each is clang-checked (`cxx/clang.txt`). Dependency files are read-only; rule `relocate legacy => :: acme` unless said.

**`crates/slip_cli/tests/verify.rs` (must verify):**
1. `wp261_r5_readonly_opening_visibility` — t01-r5.
2. `wp261_r6_both_openings_visibility` — t02-r6.
3. `wp261_libstdcxx_relocate_std_initializer_list` — s-r1, `relocate std => :: acme`: verified.
4. `wp261_libstdcxx_relocate_std_compare` — s-r2: no finding on a namespace; the indeterminates are exactly the known four (listed by name, so a new one fails).
5. `wp261_hidden_opening_kept_on_move` — t03-hidden-kept.
6. `wp261_deprecated_both_parts_kept` — t05-deprecated-kept.
7. `wp261_abi_tag_on_moved_first_opening` — t04-abi-tag-kept (guard).
8. `wp261_inline_kept`, `wp261_extern_c_kept`, `wp261_pragma_visibility_kept` — t06, t07, t08 (guards).

**`crates/slip_cli/tests/verify_wrong_images.rs` (must be rejected, with the finding named):**
9. w01-hidden-dropped — `changed legacy::mine()`, `changed legacy::S`, and no finding on `legacy` itself.
10. w02-hidden-swapped — `changed legacy::mine()`, `changed legacy::other()`.
11. w09-hidden-swapped-kinds — the 16 findings of `cxx/today.txt`.
12. w10-type-visibility-swapped — includes `changed legacy::C`.
13. w11-hidden-outer-swapped — both members.
14. w08-pragma-vis-suspended — `changed legacy::mine()` only.
15. w03-abi-tag-first — `changed b::v1` (**fails before this package**).
16. w04-abi-tag-lost, w05-deprecated-lost, w06-inline-lost, w07-extern-c-lost.

**`crates/slip_digest/tests/rules/views/` (fixtures):**
17. `visibility-owned-opening`: expectation flips to equal; its comment and §3.4's sentence about the limit go.
18. New: `visibility-readonly-opening` (r5), `visibility-both-openings` (r6), `visibility-swapped-openings` (w02), `abi-tag-first-opening` (w03), `deprecated-both-openings` (t05).
19. Unchanged and still differing: `deprecated-owned-opening`, `deprecated-dependency-opening`, `inline-reopened-plain`, `existing/shared-detail-*`.

**`crates/slip_digest/src/attrs.rs` (unit tests of the encoding):** visibility nodes not written and still checked (a bad word is indeterminate); the availability set is order- and multiplicity-free; the `first` bit; fast path equals slow path.

**Mutants, each killed by a named test:**
- M1 writes `VISIBILITY` nodes in the namespace unit again (the all-openings digest) → 1, 2, 3, 5.
- M2 writes availability nodes as ordered groups → 6.
- M3 drops the `first` bit → 15.
- M4 makes row `enclosing` item 3 write nothing → 10, 11, 12, 13 (the members carry it, not the namespace).

**Carried:** N1 (wording) and N2 (q02a, q01w) as WP-261 says.

## 6. Kiln requests

Kiln-helper cannot read Slip's repository; each request carries its own source.

**K1 (feature, small, no design in it; not blocking WP-261).** Make the namespace part of `kiln_ast::visibility` public:
`VisibilityQuery::namespace_explicit(&self, d: DeclId, ty: bool) -> Option<Visibility>` — the visibility the nearest enclosing namespace opening with an attribute gives declaration `d` (for `ty`, `type_visibility` before `visibility`), by the walk `ns_lv` already makes through `parent_ctx`. Per declaration, not per entity; independent of `VisibilityOptions` and of `d`'s own attributes; `None` when no opening around `d` has one. It must answer for a declaration made by instantiation as `lv` does. Reference sources: `e1_visibility_per_opening.cpp`, and the cases of Slip's `rules/enclosing/` restated in the request (a qualified definition outside its namespace after a hidden reopening; a friend instantiated after a plain reopening). Follow-up on Slip's side: a small package replaces `enclosing.rs`'s `opening`/`written`/`walk` by this query; a fixture that flips is resolved against clang 19 and is a defect on one side.

**K3 (defect).** A namespace-definition keeps attribute nodes that do not apply to a namespace. Seen through Slip with `[[maybe_unused]]`, `__attribute__((unused))`, `[[nodiscard]]`, `__attribute__((weak))`:
```cpp
namespace [[maybe_unused]] n1 { }
namespace n2 __attribute__((unused)) { }
namespace [[nodiscard]] n3 { }
namespace n4 __attribute__((weak)) { }
```
clang 19: each is `warning: '…' attribute only applies to …` (`-Wignored-attributes`) and no attribute is attached. Expected in Kiln: the warning, and `attrs.of_decl(ns)` empty. To confirm on Kiln's side while there: `namespace n5 __attribute__((section("s"))) { }` and `namespace n6 __attribute__((visibility("hidden"), visibility("default"))) { }` are errors in clang 19. Until it lands these nodes are class W: a split is rejected, never accepted.

**K-export (only if probe V3's wrong image verifies).** `Ast::namespace_exported(ns) -> bool`: the namespace's name is exported by its module ([module.interface]: an opening inside an export-declaration, or one that holds an exported declaration). Source: `cxx/modules/`.

## 7. Scope for WP-261

1. **`crates/slip_digest/src/attrs.rs`:** a namespace's attributes by the rule of §2.1 (a `namespace_attrs` beside `entity_attrs`, called from `decl_attrs` for `DeclKind::Namespace`), with its fast path. Nothing else in `attrs.rs` changes.
2. **`units.rs::view_units`:** the comment only ("its digest is `N`'s own unit's …" now names what the digest holds). No code.
3. **Spec:** `digest.md` §3.4 "A namespace's unit in each view": what the one digest holds; remove "Its cost: an attribute that applies only to the declarations of its own opening …". `digest-kinds.md` §10.1: the namespace rule; §1.7's last paragraph gains one sentence (an opening's visibility is written by this row and by no namespace unit). `spec/landed/digest/WP-140.md` is history and stays. Scheme: every namespace unit's bytes change; §11's rule decides the number.
4. **Tests of §5**, the four mutants, N1 and N2.
5. **Variant probes of §4** run and listed in the handback; V3 and V9 are the two not run here.
6. **Not in scope:** `enclosing.rs` (changes only after K1, in its own package); `ns_refs.rs` beyond N1; any per-view digest.
7. **Named in every brief:** no second reader, no fix-up infrastructure. Slip does not decide what an attribute means: it sorts Kiln's nodes into three classes by kind, and the default class can only reject.

Gate: `slip_digest`, and `slip_cli`'s `verify`, `verify_wrong_images`, `relocate_render_verify`, unfiltered; clippy; full ci. Trusted base: independent review, then a re-check of each fix round.
