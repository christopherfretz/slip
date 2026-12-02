# Design 224r — policy targets bind by designator, not by parsing printed names

- Status: taken (Fable design revisit of WP-224, 2026-12-01; trigger (c))
- Source review: PR #74 review (F1 WA in `classify_name`)

## 0. Diagnosis and decisions

**Why F1 happened.** The fold holds one string per entity (`OwnershipEntry::name`) and needs two things from it: "which name is this an entity of" and "which one entity is this". It gets the first by cutting the string. Any cut is a C++ name grammar. The same cut is in the WP-220 harness (`kept_names`), and its wrong answer (220c MF1) is the same class from the other side: display names of one name's entities differ (`template <class> int legacy::f(...)`, `legacy::lts_1::In`, `aa`), so cutting under-binds.

**Decisions.**

1. **Targets are compared, never parsed.** `classify_name` is deleted. No code decides "full or base" from the target's text. The form of a target is decided by which index it hits.
2. **The name of an entity is a record, written at extraction from Kiln's records: the `Designator`** (enclosing namespaces, each with its inline bit; Kiln's `DeclNameView` as Slip's `keys::Name`; Kiln's spelling of the simple name). One function produces it (`slip_digest::Keys::designator`), for the fold's `OwnershipEntry` and for verify's `Record`.
3. **Three target forms, one meaning each:**
   - `@<hex>`: one unit, by unit id (§2);
   - a **name target**: every entity of that name in that namespace (a set, by definition; §1.3);
   - a **label target** (anything else): one unit, by equality with its whole display name; two or more is `PolicyAmbiguous`. Interim: this is the half of ledger row 100 that remains, and Kiln's KQ2 (WP-3872) replaces it (§6 P-c).
4. **One `@`:** a 16 to 64 digit prefix of a **unit id**, the same rule and the same resolver in the policy and in `slip declare`.
5. **No Kiln request is needed for the designator.** Every field exists in Kiln today (`NamespaceData::is_inline`, `names.view`, `AstNames::write_name`, the semantic parent chain the walk already follows). Two Kiln items remain: the F3 linkage defect (new) and KQ2 (sent).
6. **Extraction stays policy-independent** (`relocate/mod.rs`: "nothing here reads a policy"). Name and key targets bind at the fold from blobs; a policy edit never costs a parse.

## 1. Q1: binding without parsing printed names

### 1.1 The record

`slip_model::designator` (new module; the one home of everything below):

```
Designator := scope: list<ScopeSeg>     enclosing namespaces, outermost first; empty = global
              name:  keys::Name         forms identifier (1), operator (2), literal_operator (6) only
              spelling: bytes           Kiln's write_name of the simple name: `f`, `operator<<`, `operator""_x`
              how:   u8                 0 declared, 1 block_first, 2 friend_first
ScopeSeg   := flags: u8                 bit 0 inline, bit 1 unnamed
              name:  bytes              empty iff unnamed
```

`spelling` is there so that Slip holds no operator spelling table; identity is `name`, text is `spelling`.

`OwnershipEntry` gains `designator: Option<Designator>`. Wire: flags bit 3 `has_designator` (the designator follows `unit`), bit 4 `no_designator` (none, by the table below). A current writer sets exactly one. An entry with neither is from an old blob: a fold whose policy has any non-`@`, non-wildcard target and meets such an entry fails closed (`FoldError::BlobWithoutDesignators`, naming the file). No silent under-binding. `name` and `namespace_path` are unchanged (digests and the wildcard keep them).

### 1.2 Which entity has which designator (extraction; `Keys::designator(e)`)

Scope is the semantic namespace chain (the walk's `key_namespace`), never the lexical one. Name is `Walk::plain_name` (unmapped by rules).

| Entity | Designator |
|---|---|
| Function, variable, class, enum, alias, concept, namespace alias; function, class, variable and alias template, at namespace scope | scope, its own name, `declared` |
| Operator function / template at namespace scope | name `operator(n)`, spelling `operator<<`, `operator()`, `operator new[]`, `operator co_await` as Kiln writes it |
| Literal operator | name `literal_operator(suffix)`, spelling `operator""_x` |
| Explicit specialisation, partial specialisation, deduction guide | **its template's designator** (it is an entity of that name; this is the F1 fix: `operator< <X>` has name `operator(<)`, whatever its arguments print as) |
| Entity first declared at block scope (`Keys::is_local_extern`) | innermost enclosing namespace's scope, its name, `block_first` |
| Friend with no namespace-scope declaration (hidden friend, pattern's friend) | the namespace it is a member of, its name, `friend_first` |
| Unnamed class or enum named by a typedef or declarator (`Name::UnnamedBy(identifier)`) | scope, the naming identifier (`typedef struct {} T;` and `struct {} obj;` are designated by `T` and `obj`) |
| TU-local entity (`static`, in an unnamed namespace) | as its form above; an unnamed namespace is a segment with bit 1 |
| Conversion function, constructor, destructor, any class member (member specialisation, anonymous union member), enumerator of a scoped enum | **none** (its scope is not a namespace); `@` or label; the SF-I2 unit mapping applies as today |
| Closure type, other unnamed class or enum (`UnnamedOrdinal`, `Local`), content-keyed unit (`static_assert`, using-directive, `asm`), using-declaration, shadow, decomposition, binding | **none**; `@` or label |

### 1.3 The matching rule (fold; `slip_model::designator::Index`)

A target is trimmed and loses a leading `::`. Then, in order:

1. **`@<hex>`** (first byte `@`): §2.
2. **`<path>::*`** (last three bytes): unchanged (`namespace_path` prefix).
3. **Name target.** `N` = entries one of whose **renderings** is byte-equal to the target. A rendering is `seg::seg::…::spelling`, where an unnamed segment is `(anonymous namespace)` and must be written, and any subset of the inline segments may be left out (`legacy::In` and `legacy::lts_1::In`; [namespace.def] inline namespace set, as [dcl.meaning] looks a qualified name up). More than 6 inline segments: only the full and the fully elided renderings. No whitespace normalisation: the spelling is what `slip units` prints.
   - If `N` is not empty the entry binds **all of `N`**: every overload, every function template of the name, a class and a function of one name, `block_first` and `friend_first` entities, every specialisation and guide of those templates, and TU-local entities of that name in every file. No ambiguity guard.
   - When `N` maps to two or more units, the fold output's `notes` list them with their unit ids (`policy: stay legacy::counter binds 2 units: …`).
4. **Label target** (interim, row 100). `L` = entries whose display name equals the target under today's `normalise_signature` (both sides); a `block_first` entry's label is its namespace-qualified name as today, chosen by `how == block_first`, not by searching the string for `::`.
   - Asked only when `N` is empty. If `N` is not empty and `L ⊄ N`, the entry is `PolicyAmbiguous` (a label of one entity reads as the name of another).
   - `L` mapped to units (§3) with two or more distinct units: `PolicyAmbiguous`, PR #74's message, listing unit ids.
   - One unit: bound.
5. Nothing: `PolicyNamesNothing`. The message may add up to 8 renderings and labels that contain the target as bytes (a hint, never a binding).

What the user writes, concretely:

| Written | Form | Binds |
|---|---|---|
| `stay legacy::use` | name | both `use` overloads (WP-224 repro) |
| `stay legacy::use(legacy::TS<L>)` | label | two units: refused, with both unit ids |
| `stay legacy::operator<<` | name `operator(<<)` | the shift only (F1) |
| `stay legacy::operator<` | name `operator(<)` | the template and its three specialisations |
| `stay legacy::operator< <X>(X, X)` | label | that specialisation, if one unit prints so |
| `stay legacy::operator""_x` | name | the literal operator(s) `_x` |
| `stay legacy::S::operator int()` | label (no designator) | one unit, through `unit` (SF-I2) |
| `stay legacy::TS<L>` | label | two units: refused (F2) |
| `stay legacy::In` | name, inline elided | `legacy::lts_1::In` (row 100) |
| `stay legacy::ff`, `legacy::f` | name | the function template too (row 100, 220c MF1) |
| `stay legacy::aa`, `legacy::tget` | name | the block-scope `extern`, the hidden friend (row 100) |
| `stay legacy::(anonymous namespace)::f` | name | every such `f`, in every file, with the note |
| `stay legacy::counter` (`static` in two files) | name | both, with the note (F6b) |
| a closure, `(anonymous struct 1)` | label or `@` | one unit or refused |

F5's three misreads have no code path left: `call<&legacy::operator<>(int)` and `f<'('>(int)` are labels compared whole, and `x (name-independent 2)` is a class member (no designator).

### 1.4 Why not the other options

- *Key only, names for discovery:* 35 of the 44 policy lines in `tests/transform/migrate` and design 09 §3.1 name entities by C++ name. Keys are the escape, not the vocabulary.
- *A structural target syntax to parse (`operator` + token):* a second reader of operator names in Slip, thrown away when KQ2 lands. Equality with a rendering needs none.
- *KQ2 for everything:* it needs a parsed unit, so it would make extraction read the policy; and lookup cannot see hidden friends and block-scope entities. The designator stays after KQ2; only labels go (§6 P-c).

**Reach.** A policy is, at the fold, sets of unit ids. The designator is the structural selector (`scope`, `name`, `kind`, `how`) a `<slip/meta.h>` predicate can read later; any selection compiles to `@` lines.

## 2. Q2: one `@<key>`

**Unit id** (one definition, `spec/model.md`, new section "Unit ids"; `spec/migrate.md` §4.2/§7 and `spec/exec.md` (declare, units) refer to it and say nothing else):

- program-wide unit: its `KeyId`;
- TU-local unit declared in `file`: `local_unit_key(KeyId, file)` (the function and its tag `slip.migrate.local_unit.v1` are unchanged; it is renamed in prose only).

**`@<hex>`**: `@` and 16 to 64 lower-case hex digits, a prefix of a unit id. One resolver, `slip_model::unit_ref::resolve(hex, ids) -> One | None | Many(ids)`, used by `resolve_policy` and by `declare`:

- one unit id starts with it: that unit;
- two or more: `PolicyAmbiguous` / declare's `Ambiguous`, listing the full ids;
- none: `PolicyNamesNothing` / `NoUnit`. If the digits prefix the raw `KeyId` of TU-local units, the message lists their unit ids and files. It never binds: `@<raw KeyId>` of a TU-local unit names nothing, in both tools.
- In `declare`, a TU-local record answers to `local_unit_key(id, f)` for each `f` of `Record::files`, and the line then carries the record's `KeyId` as today.
- *Correction (2026-12-01, review of P-b finding 1, the coordinator's ruling):* not "each `f` of `Record::files`", which made `slip units` and `declare` work out unit ids apart from the fold (three ids for a `static` declared in a header and defined in two files, where the fold has one). `f` is the file of the unit's **first declaration in its translation unit** (Kiln's order, the expansion file), as the fold has it and `spec/model.md` §3.1 says; one function, `slip_digest::query::unit_id_of`, gives every unit id to both (`Keys::unit_id`, `Record::unit_id`), and a record answers to one id. A TU-local unit id hashes an absolute path: it is per checkout.

`Policy::parse` and `validate` accept 16 to 64 digits. The basis stores the entry as written; every fold resolves it again, so a prefix that stops being unique fails closed. Also refused by `validate`: a target with `#` or a line break (F6c).

**What `slip` prints.** Every listing prints the first 16 digits of the unit id; when two ids of one listing share them, both are printed in full. A message that asks for a choice (`PolicyAmbiguous`, `Ambiguous`) prints 64. `slip units` prints one line per (TU-local unit, file), with the unit id's prefix (*corrected 2026-12-01:* one line per unit id, the file its first declaration's in its TU; see the correction above). `slip units --fields` prints, tab-separated: unit id (64), `KeyId` (64), kind, class, flags, rendered designator or `-`, file or `-`, name. §7's "canonical Digest text form printed by slip" becomes "a prefix of a unit id as `slip units` prints it".

## 3. Q3: ambiguity

- **A name target is a set and is allowed to bind several entities** (F6b: yes). The meaning is "everything declared as that name in that namespace", which is what the user wrote; it is reported (the note of §1.3, and `FoldOutput::bindings`: per entry, its form and unit ids).
- **`PolicyAmbiguous` is for the forms that mean one unit:** a label, and a key prefix.
- **"Two or more distinct units" counts distinct unit ids after the SF-I2 mapping** of non-unit entities to their units (F6a): two anonymous-union members of one union are one unit.
- Specialisations: a pin on a specialisation stays allowed and keeps reason `S3Policy`; S7 and `check_ties` put its template and siblings on the same side. The spec text says so: pinning a specialisation is pinning its template's family.

## 4. Q4: F3

**Kiln request (new, normal; number from kiln-helper).** *Linkage of a template specialisation ignores its arguments.* `Ast::linkage(d)` for an explicit specialisation, partial specialisation or instantiation (function, class, variable) must be the weaker of the template's linkage and that of every entity its template arguments name, through compound types, packs, nested specialisations, template template arguments, and pointer or reference non-type arguments ([basic.link]/15: "a specialization of a template with any TU-local template argument" is TU-local). Slip also asks for `Ast::is_tu_local(d)` per [basic.link]/15, which is the question it has.

Repro (clang 19: `t _ZN6legacy1fIN12_GLOBAL__N_11XEEEiT_` in each object; the program returns 12):

```cpp
// h.h
namespace legacy { template <class T> int f(T) { return 0; } }
// a.cpp (b.cpp the same, returning 2 and calling it from another function)
#include "h.h"
namespace { struct X {}; }
template <> int legacy::f<X>(X) { return 10; }
```

Variants to send: the specialisation written inside `namespace legacy {}` (p7b); a class and a variable template specialisation on `X`; arguments `X*`, `TS<X>`, a closure of an unnamed-namespace variable, `&static_object`; and one with an external argument (must stay external).

**Until it lands: no linkage rule in Slip** (it would be the emulation rule (c) forbids). The merged unit cannot be split by any fold decision, because every specialisation is tied to its template's side (S7, `check_ties`): pinning either entity, or the merged key, gives the same stay set as pinning `legacy::f`, and a `moves` on it alone fails `check_ties`. So the wrong identity cannot become a wrong move. This claim is a test, not prose: `fold_wp224_spec_pin_same_stay_set_as_template_pin` (over p7 and p7b: `stay @<merged>`, `stay legacy::f`, and the label give one stay set; `moves @<merged>` alone is refused). The identity test `fold_tu_local_spec_on_unnamed_arg_two_tus_two_units` lands `#[ignore]`d with the Kiln number, and a ledger row records defect, repro, location (`is_internal_linkage`), removal.

## 5. Q5: shared machinery with WP-220

Yes: one mechanism.

- `slip_digest::records::Record` gains `designator: Option<Designator>`, from the same `Keys::designator`. `Record` is built in process, so no stored format changes.
- `slip units --name <target>` (repeatable) lists the units §1.3 step 3 binds, through the same `designator::Index`. It is also the user's answer to "what will `stay legacy::f` bind".
- The harness's `kept_names` is replaced: for each `stay` target, the unit ids of `slip units --name <t>` over the **pre-image**, one `kept @<id>` each; if none, the units whose display name is byte-equal to the target (the label form, no `split('(')`, no `contains('(')`); if none, `unbound no_unit <t>`.
- 220c MF1 closes by construction: `legacy::f(int)` and the template `legacy::f(T*)` have one designator, so both are kept and the wrong image is rejected. No `unbound partial` rule is needed.
- Ledger: row 100 shrinks to "labels: `normalise_signature` and whole-name equality for targets with no designator hit; removal KQ2". Row 101 shrinks to "the harness's label equality; removal KQ2", and its fail-closed column becomes true. The `stay_target_unnamed` pins whose target a designator binds come off (inline namespace, function template, block-scope, hidden friend); the handback lists each.
- The planner's `kept_keys` are unit ids; with §2, `declare` binds a TU-local stayer's `kept @<id>`. Pins that were `unbound no_unit` for that reason come off, listed.

## 6. Q6: packages

Order: P-a, then P-b on main with P-a merged. K-1 any time. P-c after KQ2.

### P-a: PR #74 fix round 1 (neon; trusted base; independent review)

Bug class to name in the brief: **name structure re-derived from printed text** (FU / second reader). Neon runs its own variant probes of the class and lists them.

Work:
1. `slip_model::designator` (types, wire, renderings, `Index`) and `slip_model::unit_ref` (§2).
2. `slip_digest::Keys::designator` (§1.2). Sources are Kiln records only; a reviewer finding any string operation on a printed name here is a finding.
3. `OwnershipEntry::designator`, flags bits 3 and 4, the old-blob refusal; all four construction sites in `relocate/ownership.rs`.
4. `resolve_policy` per §1.3 and §3; `FoldOutput::bindings`; delete `classify_name`, `NameParts`, and the `contains("::")` block-scope test.
5. `Policy`: 16 to 64 digit keys; `#` and line breaks refused.
6. Spec: `spec/model.md` "Unit ids"; `spec/migrate.md` §2.2 (entry), §4.2 (rewritten from §1.3 and §3), §7; ledger row 100 rewritten; ledger row for F3.

Tests (all non-`zz`; every review finding's repro):

| Finding | Test |
|---|---|
| F1 | `fold_wp224_operator_less_spec_on_paren_arg_not_in_shl_set` (`relocate_fold.rs`, the review's p1: `stay legacy::operator<<` binds one unit; `stay legacy::operator<` binds the template and the three specialisations) |
| F1, F5, review Q2 | `designator_table` (`slip_digest`): one row per entity of §1.2 and per name of the review's Q2 list ("right" and "wrong"), asserting the designator, and that the full rendering equals Kiln's qualified name where both exist |
| F2 | `fold_wp224_targs_only_target_ambiguous_via_label_index` (p6) |
| F3 | `fold_wp224_spec_pin_same_stay_set_as_template_pin` (passes); `fold_tu_local_spec_on_unnamed_arg_two_tus_two_units` (ignored, Kiln number) |
| F4 | `policy_key_prefix_16_to_64`; `fold_wp224_key_prefix_unique_ambiguous_unknown`; `fold_wp224_raw_keyid_of_tu_local_names_nothing_with_hint` |
| F6a | `fold_wp224_two_members_of_one_unit_not_ambiguous` |
| F6b | `fold_wp224_name_target_binds_tu_local_in_two_files_with_note` (p3) |
| F6c | `policy_target_with_hash_refused_by_validate` |
| Row 100 | `fold_name_target_inline_namespace`, `_function_template_overload` (220c MF1's planner side), `_block_scope_extern`, `_hidden_friend`, `_unnamed_class_by_typedef` |
| New | `fold_label_of_one_entity_equal_to_name_of_another_refused`; `fold_name_target_over_blob_without_designators_refused`; `ownership_entry_designator_wire_round_trip_and_guards` |
| Kept | PR #74's `fold_wp224_*` and `policy_key_target_round_trip_and_guards`, updated; `classify_name_*` deleted with the function |

Mutants (each killed by a non-`zz` test, named in the handback):
- M1 label: first match only. M2 name target refused at two units. M5 unknown key ignored. M6 no `@` check in `validate`.
- D1 a specialisation's designator name taken from its own printed name (the F1 mutant).
- D2 `Index` compares `spelling` by prefix. D3 inline elision dropped. D4 elision applied to a non-inline or unnamed segment.
- D5 units counted before the SF-I2 mapping. D6 `L ⊄ N` not refused. D7 labels asked although `N` is not empty and bound as a union.
- U1 key prefix: first of several taken. U2 raw `KeyId` of a TU-local unit accepted. U3 15 digits accepted.
- B1 old-blob refusal dropped. B2 `block_first` label unqualified.

### P-b: WP-220 follow-up (an Opus implementer here, on WP-220's branch after P-a is on main)

Work: `Record::designator`; `slip units --name`, `--fields`, unit-id lines for TU-local units; `declare`'s `@` through `unit_ref::resolve`, `resolve_key_in` deleted; the harness per §5; `spec/exec.md` §8.8/§8.9; ledger row 101.

Tests (non-`zz`):
- 220c MF1: `policy_stay_name_target_binds_every_overload` (the review's `zz_review220c_stay_target_partly_bound` image is not verified), with the same-class variants: inline namespace, block-scope unit, hidden friend.
- `units_name_lists_what_the_fold_binds` (one source through both `slip units --name` and the fold: equal unit id sets).
- `declare_key_is_unit_id_prefix`: TU-local by unit id binds; by raw `KeyId` is `no unit` with the hint; prefix of two is `ambiguous`.
- `units_fields_line` and the TU-local per-file lines.

Mutants: harness binds by display name before `(`; `--name` skips function templates; `declare` accepts a raw TU-local `KeyId`; prefix of two takes the first; `--name` reads the post-image.

220c's SF1, SF2, N1 and N2 are that review's own fix round and are not changed by this design, except that MF1's interim rule (`unbound partial`) is dropped for the above.

### K-1: Kiln request, specialisation linkage (§4)

Sent with the repro and variants of §4. Slip's follow-up when it lands (S): un-ignore the identity test, add the p7b and class/variable variants as two-unit tests, delete the ledger row.

### K-2: KQ2 (Kiln WP-3872), already sent; one addendum

Add to the request: Slip will call it per observer for label targets only, and will check that for a target with no clause its answer, hidden members included, is a subset of the designator binding. So the contract must state that (a) function templates and the inline namespace set are included, and (b) the flagged members (hidden friends, block-scope) come back with the namespace they are members of. Repros: the KQ2 table as sent, plus `legacy::operator<<` beside `operator< <X>` (F1's source).

### P-c: labels to Kiln (after KQ2; S to M; trusted base)

- A per-observer `designations` section, apart from the per-file blobs and keyed by the set of label targets: for each target with no designator hit in that observer's entries, the unit ids KQ2 designates. Name and `@` targets never go to Kiln; editing them still costs no parse.
- The fold binds a label target to the union over observers, with the same one-unit guard. For a name target it checks `KQ2 ⊆ N` where an observer recorded one, and fails closed on a disagreement.
- Deleted: the label index, `normalise_signature` in `resolve_policy`, the harness's label equality, ledger rows 100 and 101.
- Tests: the row-100 table through KQ2; `legacy::f(const legacy::Mine&)` spelled three ways binds one unit; the disagreement refusal. Mutants: union replaced by first observer; the subset check dropped.
