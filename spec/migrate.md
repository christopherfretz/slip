# Namespace migration: raw facts, fact blobs, the fold engine and the basis

> Status: draft. Introduced by work package WP-175 (M4-F2).
> Design rationale: `docs/design/09-namespace-migration.md` §3.2–§3.5, §4, §5.1–§5.2 and §14.

This specification defines the on-disk formats, fold semantics, staleness
detection and consulted-entry invalidation used by multi-round namespace
migration. It is split into a standalone spec (`spec/migrate.md`) rather than
a section of `spec/edits.md` because the full format and rule specification
exceeds 300 lines.

## 1. The migration rule

A migration rule (`MigrateRule`) names a non-empty source namespace path
`from` and a distinct non-empty destination namespace path `to`:

```
MigrateRule := from: list<bytes>    non-empty; each component is a plain C++ identifier
               to:   list<bytes>    non-empty; each component is a plain C++ identifier; to != from
```

A plain C++ identifier matches `[A-Za-z_][A-Za-z0-9_]*` and is not a C++
keyword or alternative representation (`spec/edits.md` §3).

In JSON:

```json
{ "from": ["legacy"], "to": ["acme"] }
```

## 2. Per-file raw fact blobs (`FactBlob`)

A **raw fact** is a pure function of one translation unit, the migration rule
and the file ownership classes (`spec/edits.md` §2.1). A raw fact must never
depend on the stay set, the policy, a basis or any other observer. Filtering a
fact by "moves" or "stays" in the map phase is a defect.

Per-file raw facts are stored as content-addressed blobs under `<store>/blobs/<digest>`
(`spec/edits.md` §10.4), where `<digest> = BLAKE3(bytes)` is the content digest
of the encoded `FactBlob`. A writer must check whether `<digest>` is already in
the store and must not rewrite an existing blob. A reader must verify
`BLAKE3(bytes) == id` before decoding.

### 2.1 Binary encoding

```
FactBlob := format: uv              must be 1 (FACT_BLOB_FORMAT)
            file:   path            canonical absolute file path (is_file_path)
            rows:   list<FactRow>   non-empty; strictly ascending by `kind`

FactRow  := kind:    uv             >= 1
            payload: bytes          canonical encoding of fact kind `kind`
```

Invariants checked by `FactBlob::from_bytes` and `FactBlob::validate`:

| # | Rule | Error kind |
|---|---|---|
| 1 | `format == 1` | `UnsupportedVersion` |
| 2 | `file` is a canonical file path (`is_file_path`) | `Malformed` |
| 3 | `rows` is non-empty | `Malformed` |
| 4 | Every `row.kind >= 1` | `Malformed` |
| 5 | `rows` are strictly ascending by `kind` | `Malformed` |
| 6 | For built-in kinds `1..=7`, `row.payload` satisfies that kind's decoder and invariants | `Malformed` |
| 7 | For unknown kinds `kind >= 8`, `row.payload` is accepted verbatim | — |
| 8 | A kind 7 row has a kind 1 row in the same blob, and each of its keys is a `dependency` entry of that row's list of the same name (`entities` / `local`) | `Malformed` |

Rule 7 guarantees forward extensibility: later packages (M4-F3, M4-F5, …) add
new fact kinds (`kind >= 8`) in the same shard section and the same `FactBlob`
format (`format = 1`) with no version change to existing blobs.

### 2.2 Built-in fact kinds (`1..=7`)

#### Kind 1 — `ownership` (`FACT_KIND_OWNERSHIP`)

Records entities under `from` observed in `file`, read from `slip_digest`'s
`Output::made` and `Output::fixed` (`FixedAs::M`) lists
(`spec/landed/verify/WP-146.md`), together with:

- explicit and partial template specialisations under `from`, classified by
  `spec/verify.md` §2.1 (`Keys::owned`),
- written deduction guides under `from`, classified by `Keys::owned` of the
  template they guide (`09` §4 S1), and
- internal-linkage / unnamed-namespace units under `from` (which are omitted
  from `made`/`fixed`), stored separately in `local` under the entity's first
  declaring file so unrelated translation units defining the same local name
  stay independent (`local_unit_key(key, file) = H("slip.migrate.local_unit.v1",
  key ‖ bytes(file))`; `09` §8).

```
OwnershipFact  := entities: list<OwnershipEntry>   program-wide; strictly ascending by `key`
                  local:    list<OwnershipEntry>   TU-local declared in this file; strictly ascending by `key`; disjoint from `entities`
OwnershipEntry := key:            digest           pre-image KeyId under `from`
                  kind:           KeyKind          spec/digest-kinds.md §3.1
                  dependency:     bool             0 = owned/rebuilt, 1 = dependency (S1)
                  name:           str              non-empty qualified display name
                  namespace_path: list<bytes>      enclosing namespace path (components non-empty, no NUL)
```

At least one of `entities` or `local` must be non-empty.

#### Kind 2 — `defined` (`FACT_KIND_DEFINED`)

Records functions and variables with external linkage under `from` (excluding
builtins and template patterns) declared in owned (non-read-only) files (S2).
Deleted, defaulted and pure-virtual functions count as defined; `extern template`
explicit instantiation declarations do not. Class members, implicit/explicit
instantiations of class, function and variable templates, and declared-only
hidden friends (`FriendKind::Undeclared` on every redeclaration, with a class
lexical context; `09` §4 S4) are not units (`09` §4 S2): they are recorded
separately in `declared_only_members` with their enclosing namespace-scope
class or primary template unit (explicit and partial specialisations remain
their own units) and whether they are virtual.

```
DefinedFact        := defined:               list<digest>              strictly ascending
                      declared_only:         list<digest>              strictly ascending; disjoint from `defined`
                      declared_only_members: list<DeclaredOnlyMember>  strictly ascending by `member`; disjoint from `defined` and `declared_only`

DeclaredOnlyMember := member:     digest                               pre-image KeyId of the class member (`member != unit`)
                      unit:       digest                               pre-image KeyId of its enclosing namespace-scope class unit
                      is_virtual: bool                                 1 iff virtual (written or overriding)
```

At least one of `defined`, `declared_only` or `declared_only_members` must be non-empty.

#### Kind 3 — `members` (`FACT_KIND_MEMBERS`)

Records every owned `namespace` opening under `from` in `file` (including
nested unnamed namespaces, with an anonymous path marker). Each `MemberUnit` is
keyed by its enclosing **namespace-scope unit** (`09` §2) — using raw `KeyId`
for program-wide units and `local_unit_key(key, declaring_file)` for TU-local
(internal-linkage / unnamed-namespace) units — not by a nested class member or
a class-, function-, or variable-template instantiation (so out-of-line member
definitions and explicit instantiations such as `void Dep::f() {}`,
`int Dep::x = 0;`, `template void S<long>::m();`, `template int S<long>::sm;`,
`template struct S<long>::Inner;`, `template int vv<int>;` and
`extern template void ft<int>(int);` carry their enclosing class or primary
template's key, while explicit and partial specialisations remain their own
units). Member-level explicit instantiation rows in `decl_extents` that are not
direct `ast.decls.members(ns)` entries are attributed by file-range containment
to their innermost opening (and into member-level `#include` directives when
included). Units declared through a member-level `#include` (nested openings
included) are recorded at the `#include` directive's file range; a nested
opening written wholly by one macro invocation has its units recorded at the
invocation's file range with a `macro_expansion` barrier.

**Inclusions and views (WP-175 fix round 4).** An opening is read per
**inclusion** (`entry_bounds`), not per file: a header included twice in
one translation unit contributes the members of each inclusion. Inclusions
with the same view `(namespace_path, in_included_root)` merge into one
`NamespaceOpening` (members and barriers unioned, `has_skipped_group`
or-ed); each distinct view keeps its own entry, so one `open_offset` may
appear more than once. An owned opening whose path is **not** under `from`
but some enclosing namespace of which is in an includer (`namespace other {
#include "x.h" }`) is recorded as a view with `in_included_root == true`
and no members or barriers. A unit under `from` written in this file
outside every opening under `from` (a qualified file-scope declaration:
`template <> struct legacy::P<int> { … };`, an explicit instantiation) is
listed in `outside`: status `outside_opening` (`09` §5.1 M7). An entity
tied to a class by a friend-first declaration (`09` §7 U4) is recorded as a
member at each of its class's spans (and in `outside` with a class there):

```
MembersFact      := openings: list<NamespaceOpening>   strictly ascending by (open_offset, namespace_path, in_included_root)
                    outside:  list<digest>             strictly ascending; at least one of `openings` and `outside` non-empty
NamespaceOpening := namespace_path:    list<bytes>     non-empty; components non-empty, no NUL
                    is_inline:         bool
                    open_offset:       uv              file byte offset of opening start
                    body_lo:           uv              byte offset immediately after `{`
                    body_hi:           uv              byte offset of `}`
                    close_offset:      uv              byte offset immediately after `}`
                    members:           list<MemberUnit>      strictly ascending by (lo, hi, key)
                    barriers:          list<MemberBarrier>   strictly ascending by (lo, hi, kind)
                    has_skipped_group: bool            true iff a skipped conditional group lies at member level
                    in_included_root:  bool            true iff the enclosing root opening under `from` is in an includer file

MemberUnit    := lo: uv, hi: uv, key: digest           body_lo <= lo < hi <= body_hi
MemberBarrier := lo: uv, hi: uv, kind: BarrierKind     body_lo <= lo <= hi <= body_hi
BarrierKind   := directive = 1 | include = 2 | macro_expansion = 3 | unrecognised = 4 | skipped_group = 5
               | foreign_opening = 6
```

Offsets must satisfy `open_offset <= body_lo <= body_hi <= close_offset`.

**Foreign openings (WP-175 fix round 6).** A namespace under `from` whose
extent or body is not within one inclusion of one file (its two ends,
mapped out of macro expansions, lie in different inclusions: `open.h` =
`namespace v2 {` and `close.h` = `}`, or a root written by `begin.h` /
`end.h`) is a **foreign namespace**. It has no `NamespaceOpening` of its
own, and:

- its enclosing opening carries a `foreign_opening` barrier at its **home
  span**, the part of its text in that opening's inclusion (an end reached
  through an `#include` maps to that directive's range; with no such part,
  the barrier covers the opening's whole body);
- every opening inside it carries a `foreign_opening` barrier over its
  whole body;
- the units written in it (before any opening inside it) are recorded as
  members **at the home span**, never at their own spans, so one span
  holds them all and the fold can pin them together;
- when it has no enclosing opening of this translation unit (the root
  written by headers), an **owned** unit written in it fails the extract
  closed (`unit_unknown: owned unit … is written in a namespace opened by
  one included file and closed by another`): no opening of any file holds
  its text, so nothing could move it. A dependency's units there are no
  error (they stay, S1).

*Version rule.* `foreign_opening` is a new `BarrierKind` code inside
`FACT_BLOB_FORMAT` 1. WP-175 is unreleased, so no blob with format 1 was
written without it and the format number is not bumped. A reader rejects
an unlisted code (`unlisted BarrierKind value`, malformed), so a reader
that predates code 6 fails closed on a blob that carries it rather than
folding the opening as if it had no barrier. Any later code follows the
same rule until the first release; after it, a new code bumps
`FACT_BLOB_FORMAT`.

#### Kind 4 — `primaries` (`FACT_KIND_PRIMARIES`)

Records S7 template dependency edges from explicit or partial specialisations,
explicit instantiations and written deduction guides to their primary template
(and any intermediate partial specialisation), and (WP-175 fix round 4, `09`
§7 U4) one edge `dependent = entity, primary = class` for each entity whose
first declaration is an unqualified friend declaration in a class under
`from` (written to the file of the friend declaration):

```
PrimariesFact := links: list<PrimaryLink>   non-empty; strictly ascending by (dependent, primary)
PrimaryLink   := dependent: digest
                 primary:   digest          dependent != primary
```

#### Kind 5 — `existing` (`FACT_KIND_EXISTING`)

Records **owned** entities already declared under `to` (residents, `09` §2 —
read-only dependency declarations under `to` are excluded), partitioned by
`Keys::is_program_wide` (`spec/landed/digest/WP-144.md`, evaluated on the
entity's representative declaration). Only an entity **keyed directly under a
namespace** is listed (its key's parent is the key of the namespace that is its
semantic parent; WP-197): a class member follows its class, a specialisation is
keyed under its template, and a friend keyed in its class or a C-linkage entity
is not a namespace member, so none of them is a line `existing` can name
(`spec/verify.md` §2.3) or an entry of `Declared.existing`:

```
ExistingFact  := program_wide: list<ExistingEntry>   strictly ascending by `key`
                 local:        list<ExistingEntry>   strictly ascending by `key`; disjoint from `program_wide`
ExistingEntry := key:  digest
                 kind: KeyKind
                 name: str                           non-empty display name
```

At least one of `program_wide` or `local` must be non-empty.

#### Kind 6 — `used_declared_only` (`FACT_KIND_USED_DECLARED_ONLY`)

Records pre-image keys of declared-only class members used in `file` (explicit
reference, call, address-of, or implicit call such as copy/move constructor,
conversion operator, destructor, `new`/`delete`, or static data member use) and
whether this file's use record is incomplete (`09` §4 S2):

```
UsedDeclaredOnlyFact := incomplete: bool          1 iff this file's use record is incomplete (per-observer: counts as using only declared-only members seen by observers that reference this blob)
                        used:       list<digest>  strictly ascending member keys
```

At least one of `used` must be non-empty or `incomplete == true`.

#### Kind 7 — `only_by_inclusion` (`FACT_KIND_ONLY_BY_INCLUSION`; WP-197)

Records, for this blob's kind 1 row, the `dependency` entries whose entity is a
dependency entity **only by the per-inclusion rule** in this observer
(`spec/verify.md` §9.2: every declaration lies in a file that is not read-only
by its own path but is entered through a read-only one; the walk's predicate
`Keys::only_by_inclusion`, `slip_digest`'s one implementation) **and** that
`slip verify` counts as an owned member there: keyed directly under a namespace
(not `c_linkage`), not an explicit or partial specialisation, and not a
deduction guide of a template that is not owned. Such an entity is a member in
§9.2's `direct(r)` when it is left in the old namespace, so it is not an
all-observer dependency for `kept` (§4.3) even though kind 1 says
`dependency: 1`. Kind 1's payload is unchanged.

```
OnlyByInclusionFact := entities: list<digest>   strictly ascending; each a dependency entry of kind 1's `entities`
                       local:    list<digest>   strictly ascending; each a dependency entry of kind 1's `local` (raw key)
```

At least one of `entities` or `local` must be non-empty. A blob with no such
entry has no kind 7 row.

## 3. Shard section 40 (`facts`)

Section id **40** (`facts`) of a `SHRD` container (`spec/model.md` §8) carries
the observer fact together with the content digests of that observer's per-file
`FactBlob`s. Section id `35` is WP-150's `ownership`, `36`–`37` are WP-154's
`token_use` and `watched_rows`, and `38`–`39` remain unassigned.

```
Facts := rule:        MigrateRule
         pp_complete: bool          1 iff preprocessing completed cleanly
         blobs:       list<digest>  strictly ascending FactBlob content digests (may be empty)
```

Invariants:

| Rule | Offset | JSON path |
|---|---|---|
| phase is `map` | first byte of section payload | `sections.facts` |
| status is `ok` or `diagnosed` | first byte of section payload | `sections.facts` |
| `rule` satisfies §1 | offending component or `rule` | `sections.facts.rule…` |
| `blobs` strictly ascending | offending digest | `sections.facts.blobs[i]` |

## 4. The fold engine

The fold (`slip_reduce::fold`) is a pure, deterministic function over the
round's map shards, the blob store, optional pre-image source files, the
migration rule, the policy, pins from earlier rounds, and zero or more
pluggable `FoldRule` implementations.

### 4.1 Streaming and observer-order independence

1. The engine streams shards one by one in plan order, checking each shard's
   header, phase (`map`), error diagnostics (`Outcome::status` / `errors`),
   presence of section 40 (`facts`) and rule equality. Any observer with error
   diagnostics fails the fold (`ObserverErrors`: `observer <file> has errors`,
   naming each such observer and its first error; `09` §3.1). A missing shard
   or a shard lacking `facts` is an error (`MissingObserver`); a missing
   observer is never folded as "saw nothing".
2. The engine records the observer set `observers` (sorted) and accumulates
   distinct blob multiplicities in a map keyed by `Digest`. Each `Shard` is
   dropped immediately after reading its `facts` section, keeping peak memory
   independent of observer count.
3. Each distinct `FactBlob` is fetched once in ascending `Digest` order, its
   content digest is verified (`BLAKE3(bytes) == blob_id`), and its rows are
   ingested into canonical sorted maps/sets. Because ingestion visits distinct
   blobs in canonical `Digest` order and merges with commutative, idempotent
   operations (set union, boolean OR, deterministic lexicographical tie-break),
   the fold output and basis digest are completely independent of observer order.

### 4.2 Policy resolution

Policy entries (`§7`) are resolved against an O(1)-indexed map of normalised
entity names observed across all blobs (`normalise_signature` collapses
whitespace around C++ punctuators so `const legacy::Mine&` equals
`const legacy::Mine &`):

- `stay <target>` and `moves <target>` match entities whose normalised display
  name equals `normalise_signature(<target>)`, or (when `<target>` contains no
  `(`) function signatures whose normalised qualified name before `(` equals
  `normalise_signature(<target>)`.
- `stay <path>::*` matches every entity whose `namespace_path` has `<path>` as
  a prefix.
- Any `stay` (including `stay <path>::*`) or `moves` entry that matches no
  entity in any observer fails the fold with `PolicyNamesNothing`:
  `policy: <directive> <target> names no entity` (`09` §3.1).

### 4.3 Stay set fixed point (S1, S2, S3, S6, S7 + pluggable rules)

The stay set maps `KeyId -> non-empty sorted set of StayReason`:

1. **S1 (`S1Dependency`)**: every entity with `ever_dependency == true` in any
   ownership fact stays.
2. **S2 (`S2DeclaredOnly`)**:
   - every namespace-scope entity in `union(declared_only) \ union(defined)`
     not matched by policy `moves` stays (`moves` overrides S2 only; never S1);
   - for every `DeclaredOnlyMember { member, unit, is_virtual }` whose `member`
     is not in `union(defined)`, its enclosing namespace-scope class or primary
     template `unit` stays iff `is_virtual == true`, `member` is in
     `union(used_declared_only)`, or some observer that saw `member` (in one of
     that observer's own fact blobs) referenced a `UsedDeclaredOnlyFact` with
     `incomplete == true` (per-observer incompleteness, never pooled across
     observers; `09` §4 S2), and neither `member` nor `unit` is matched by
     policy `moves`. A class member itself is never a unit in the stay set.
3. **S3 (`S3Policy`)**: every entity matched by policy `stay` (including
   `stay <namespace>::*`) stays.
4. **S6 (`S6Pin`)**: every entity in `pins` stays.
5. **Fixed-point loop**: bounded by `FoldOptions::max_fixed_point_steps`
   (default `10_000`; exceeding it fails closed with `FixedPointLimit`),
   repeatedly apply:
   - **S7 (`S7Primary`)**: via a frontier worklist so each staying node's
     incident `PrimaryLink`s are traversed at most once, propagate
     bidirectionally (`09` §4 S7 "iff"): when a primary stays, every dependent
     stays (`S7Primary`); when a dependent (explicit specialisation, partial
     specialisation, or deduction guide) stays under S2–S6, its primary stays
     (`S7Primary`) and all sibling dependents follow. A friend-first entity and
     its class (`09` §7 U4) are linked the same way. A key that already stays
     for any reason gets no `S7Primary` from a neighbour (so a specialisation
     held by S2 that pulls its primary in is `[S2DeclaredOnly]`).
   - **Pluggable `FoldRule::step_stay`**: each registered rule inspects the
     current stay set and returns `(key, reason)` pairs to add.
   Stop when a full iteration adds no `(key, reason)` pair.
6. **Tie guard (`friend_first_declaration`, `09` §7 U4; WP-175 fix round 5)**:
   after the fixed point, every `PrimaryLink` (a friend-first tie or an S7
   link; the fold does not tell them apart) has both ends staying or both
   moving; otherwise the fold fails closed with
   `FoldError::FriendFirstDeclaration` (`fold: friend_first_declaration: ...`).
   S7's iff makes this unreachable; it is the guard for a fold that would not
   hold it.

The `kept` (program-wide) and `local_kept` (TU-local `(raw_key, file)`) lists
in `StaySetPart` are the stay set minus every entity that is a dependency
entity in *every* observer that declares it and is never a member there
(`ever_dependency && !ever_owned && !ever_only_by_inclusion`, where
`ever_only_by_inclusion` ORs kind 7 over every blob that names the key, per
entity and per `(local key, file)`; WP-197), regardless of any other stay
reasons. An S1 entity that some observer sees only by inclusion is in `kept`:
left in the old namespace, it counts in `slip verify`'s `direct(r)` unless
`Declared.kept` lists it (`spec/verify.md` §9.2). Every owned stay-set key (i.e. every key
not excluded as an all-observer dependency) MUST appear as a `MemberUnit` or in
`outside` (status `outside_opening`) in at least one `MembersFact`; otherwise
the fold fails closed with
`FoldError::UnitUnknown` (`unit_unknown`), never silently moving a staying
entity.

**The mirror (WP-175 fix round 6).** Every owned **moving** key (an entity
with `ever_owned == true` outside the stay set) MUST likewise appear as a
`MemberUnit` or in `outside` in at least one `MembersFact`; otherwise the
fold fails closed with `FoldError::MoverUnknown` (`fold: unit_unknown: owned
moving unit …`): its uses would be requalified with nothing moving its
text. Ownership entries of kind `specialisation`, `partial_specialisation`
and `deduction_guide` are not checked here: such an entry may be a class
member whose unit is its class (`template <> template <> int
S<int>::mt<int>(int)`, a member partial specialisation, a member deduction
guide), and the facts do not tell it from a namespace-scope unit. The case
that leaves a unit unrecorded (a root written by headers) fails the extract
closed for units of every kind (§2.2, kind 3).

### 4.4 Block dispositions (M1–M3), refusals and file-byte runs

For each owned namespace opening `(file, open_offset)` merged across all
observers (union of `members`, union of `barriers`, OR of `has_skipped_group`,
and the set of distinct `(namespace_path, in_included_root)` views),
stayers, movers and skipped groups of nested openings in the same file are
counted by offset containment (`parent.body_lo <= child.open_offset &&
child.close_offset <= parent.body_hi`):

- **M1 (`AllMovers`)**: zero total stayers in this opening and its nested
  openings (`runs` is empty).
- **M2 (`AllStayers`)**: at least one total stayer, zero total movers, no
  skipped group in this opening or any nested opening, and not enclosed by a
  `Mixed` opening (`runs` is empty); and every opening of a root kept whole
  under "Empty pin sets" below.
- **M3 (`Mixed`)**: otherwise — including when every visible member is a stayer
  and `has_skipped_group == true` (`09` §5.2), or when a nested opening holding
  stayers sits inside a `Mixed` outer opening (so its stayers are wrapped at
  the innermost level up to the root).

Block and member-level refusals (`BlockRefusal`):

An opening none of whose views has a path under `from` (it is only ever
included inside another namespace) is not a block of the migration and has no
`BlockDecision`.

- Mixed member-level `#include` -> `include_split` pinning its movers.
- One member span (same `lo` and `hi`) holding a direct stayer and a direct
  mover that no member-level `#include` or macro expansion explains (one text
  read two ways by two inclusions or two observers, WP-175 fix round 4) ->
  `include_split` pinning the movers at that span.
- Mixed member-level macro expansion -> `macro_body` pinning its movers.
- Owned included file with `in_included_root == true` and `Mixed` disposition,
  OR any non-`AllStayers` block whose observers disagree on
  `(namespace_path, in_included_root)` (the views of every inclusion, views
  outside `from` included) -> `include_split` pinning the block's subtree
  movers across every view.
- Macro-written braces (`body_lo == open_offset` or `body_hi == close_offset`)
  on a `Mixed` block or a root `AllMovers` block -> `macro_body` recorded on
  the block's **root opening**, pinning the root opening's subtree movers and
  suppressing partial wraps along the ancestor chain (`09` §5.3).
- **Nesting split** (one text read two ways through the nesting of openings,
  WP-175 fix round 5): a nested or inline opening that exists in one reading
  and not in another (`#ifdef`, `#if`, or a macro written as `namespace v2 {`
  or as nothing), or under another name. The root opening of a file's
  openings is flagged when, among the openings of its subtree:
  - one member span `(lo, hi)` is a direct member of two different openings
    and a member at that span stays; or
  - a direct member of opening *i* lies inside the body of another opening *j*
    (`j.body_lo <= lo && hi <= j.body_hi`, *j* the innermost such opening,
    found as the last opening starting before `lo` or one of its ancestors),
    and that member stays or *j*'s subtree holds a stayer.

  The root is also flagged (WP-175 fix round 6) when:
  - an opening of its subtree carries a `foreign_opening` barrier (MF-F1):
    the fold does not see the foreign namespace's braces, so no wrap can be
    placed in the subtree. This is unconditional, so deliberately
    conservative: an all-mover root holding a foreign namespace could move
    whole, but is kept whole once its movers are pinned;
  - the readings disagree on the bounds of one opening (the same
    `open_offset` with different `body_lo`, `body_hi` or `close_offset`: a
    close brace placed by configuration; SF-F1) and the root's subtree holds
    a stayer. The opening's bounds are then the union of the readings'
    (least `body_lo`, greatest `body_hi` and `close_offset`). With no stayer
    nothing is wrapped and the root moves; this is no longer a bad blob.

  A flagged root refuses `include_split` at `(open_offset, close_offset)`
  pinning its subtree movers, and no block of its subtree has runs. A span
  that every reading reads as a mover writes no wrap and does not flag.

  The first check is implied by the second when the openings of the file
  nest properly (two openings holding one span both enclose the innermost
  opening holding it, so the second check fires for the one that is not
  innermost, by its own stayer or by the innermost one's): it is kept as a
  guard, and its "all readings stay" weakening (re-check f's H2) is an
  equivalent mutant.
- **Empty pin sets.** A block-level refusal (at the block's `(open_offset,
  close_offset)`) whose pin set is empty cannot be met by pinning. It is
  recorded instead at the block's root opening with the root's subtree movers
  (suppressing runs along the chain); when the root's subtree holds no mover,
  no refusal is recorded and the root and every opening in its subtree are
  `AllStayers`, skipped groups or not: nothing in their text changes (WP-175
  fix round 5; for example a block whose views disagree and that holds no
  mover, or a flagged root whose movers are pinned). So every refusal pins at
  least one key.

Pre-image file bytes are read **only** for files containing at least one `Mixed`
block, and are mandatory for every such file (missing file bytes fail closed
with `FoldError::FileRead`). For each `Mixed` opening, its direct stayers
sorted by `(lo, hi, key)` are grouped into maximal `StayerRun`s in
`O((S + M + B) log(M + B))`. Two consecutive stayers merge into one run iff:

1. No direct mover lies in `[cur_hi, next_lo)`,
2. No barrier or nested opening span lies in `[cur_hi, next_lo)`, and
3. The pre-image file slice `bytes[cur_hi..next_lo]` consists solely of ASCII
   whitespace and C++ comments (`//…` and `/*…*/`).

### 4.5 Pluggable fold rules

Later packages plug new fact kinds and fold rules into the engine via
`slip_reduce::fold::FoldRule`:

```rust
pub trait FoldRule {
    fn name(&self) -> &'static str;
    fn fact_kinds(&self) -> &[u64];
    fn ingest(&mut self, file: &[u8], kind: u64, payload: &[u8], multiplicity: u64) -> Result<(), String>;
    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String>;
    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> { Ok(Vec::new()) }
    fn finish_root(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> { Ok(Vec::new()) }
}
```

## 5. The basis format (`BASI` v1 and parts)

The folded decisions are frozen as a `BASI` container (`BasisRoot`, version 1)
referencing content-addressed part blobs: one `StaySetPart`, one
`ResidentsPart`, one `PinsPart`, and one `FileBasisPart` per owned file with a
non-empty entry.

### 5.1 Root container (`BASI`, version 1)

Container kind `BASI`, version `1`, one required section `1` (`basis`):

```
BasisRoot        := rule:       MigrateRule
                    policy:     list<PolicyEntry>         strictly ascending by (kind, target)
                    observers:  list<digest>              strictly ascending ObserverIds
                    stay_set:   digest                    content digest of StaySetPart
                    residents:  digest                    content digest of ResidentsPart
                    pins:       digest                    content digest of PinsPart
                    files:      list<BasisFilePartRef>    strictly ascending by `file`
                    extensions: list<FactRow>             strictly ascending by `kind` (>= 1)

BasisFilePartRef := file: path                           canonical file path (is_file_path)
                    part: digest                         content digest of FileBasisPart
```

The basis root identity is the tagged digest (`spec/model.md` §3):

```
BasisId = H("slip.migrate.basis.v1", encode(rule, policy, observers, stay_set, residents, pins, files, extensions))
```

### 5.2 `StaySetPart` (blob, format 1)

```
StaySetPart := format:     uv                  must be 1 (BASIS_PART_FORMAT)
               entries:    list<StayEntry>     strictly ascending by `key`
               kept:       list<digest>        strictly ascending; every key present in `entries`
               local_kept: list<LocalResident> strictly ascending by (key, file); each local_unit_key(key, file) present in `entries`

StayEntry   := key:     digest
               reasons: list<StayReason> non-empty; strictly ascending

StayReason  := s1_dependency = 1 | s2_declared_only = 2 | s3_policy = 3
             | s4_adl = 4 | s5_collision = 5 | s6_pin = 6 | s7_primary = 7
```

### 5.3 `ResidentsPart` (blob, format 1)

```
ResidentsPart := format:         uv                  must be 1
                 existing:       list<digest>        strictly ascending
                 existing_local: list<LocalResident> strictly ascending by (key, file)

LocalResident := key: digest, file: path             is_file_path(file)
```

### 5.4 `PinsPart` (blob, format 1)

```
PinsPart := format: uv             must be 1
            pins:   list<digest>   strictly ascending
```

### 5.5 `FileBasisPart` (blob, format 1)

Emitted only for files with `!blocks.is_empty() || !extensions.is_empty()`. A
map job loads `FileBasisPart` lazily only for the files it reads.

```
FileBasisPart    := format:     uv                   must be 1
                    file:       path                 is_file_path(file)
                    blocks:     list<BlockDecision>  strictly ascending by `open_offset`
                    extensions: list<FactRow>        strictly ascending by `kind` (>= 1)

BlockDecision    := open_offset: uv
                    body_lo:     uv
                    body_hi:     uv
                    close_offset: uv
                    disposition: BlockDisposition
                    runs:        list<StayerRun>     empty unless disposition == mixed
                    refusals:    list<BlockRefusal>  strictly ascending by (lo, hi, kind)

BlockDisposition := all_movers = 1 | all_stayers = 2 | mixed = 3

BlockRefusal     := lo: uv, hi: uv, kind: BlockRefusalKind, pins: list<digest>
                    open_offset <= lo < hi <= close_offset; pins strictly ascending
BlockRefusalKind := include_split = 1 | macro_body = 2

StayerRun        := lo: uv, hi: uv, keys: list<digest>
                    body_lo <= lo < hi <= body_hi; non-overlapping; keys non-empty, strictly ascending
```

## 6. Staleness (`basis_stale`) and consulted entries (shard section 41)

### 6.1 `basis_stale`

Before reducing edits of a round planned under `expected: BasisRoot`,
`slip_reduce::fold::verify_basis` (and `verify_basis_with_prior`) opens each
shard once, checks that the round's shards and facts reproduce `expected`, and
yields **no edit set** (`BasisCheckOutcome::Stale`) when any of:

1. **Observer mismatch**: an observer in `expected.observers` is missing or has
   no shard/facts (`basis_stale: observer <id> in basis is missing from round`),
   or an observer in the round is not in `expected.observers`
   (`basis_stale: observer <id> in round is not in basis`).
2. **Incomplete preprocessing**: any observer has `Facts.pp_complete == false`
   (`basis_stale: observer <id> did not complete preprocessing`).
3. **Section 41 (`consulted`) missing or stale**: any observer with
   `pp_complete == true` lacks section 41 (`ConsultedMissing`, never skipped),
   or carries a `consulted.basis != expected.root_digest()` that is not a
   supplied prior basis whose changed entries are disjoint from `consulted.keys`
   (`ConsultedBasisMismatch`).
4. **Content difference**: `folded.root_digest != expected.root_digest()`
   (`basis_stale: <first differing entry>`).

### 6.2 Shard section 41 (`consulted`)

Section id **41** (`consulted`) of a map shard (`spec/model.md` §8) records the
basis root digest the map job planned under and the sorted list of every entry
digest it queried — **positive and negative lookups alike**:

```
Consulted := basis: digest         BasisRoot::root_digest()
             keys:  list<digest>   strictly ascending consulted entry digests
```

Invariants: phase is `map`, status is `ok`, `keys` strictly ascending.

Consulted entry digests use seven registered tags (`spec/model.md` §3):

| Query | Digest |
|---|---|
| stay set (`key`) | `H("slip.migrate.consult.stay.v1", key)` |
| program-wide resident (`key`) | `H("slip.migrate.consult.resident.v1", key)` |
| file-local resident (`key`, `file`) | `H("slip.migrate.consult.resident_local.v1", key ‖ bytes(file))` |
| pin (`key`) | `H("slip.migrate.consult.pin.v1", key)` |
| block decision (`file`, `open_offset`) | `H("slip.migrate.consult.block.v1", bytes(file) ‖ uv(open_offset))` |
| per-file extension (`file`, `kind`) | `H("slip.migrate.consult.file_ext.v1", bytes(file) ‖ uv(kind))` |
| root-level extension (`kind`) | `H("slip.migrate.consult.root_ext.v1", uv(kind))` |

Given two bases (`old_root`, `new_root`) and each observer's `Consulted`
section, `slip_reduce::fold::observers_to_remap` computes the exact set of
changed entry digests (skipping unchanged file parts without loading them) and
returns every observer whose `basis != old_root.root_digest()` or whose `keys`
intersect the changed set.

## 7. Policy file text format

A policy file is UTF-8 text parsed by `slip_model::migrate::Policy::parse`:

- Comments begin with `#` and run to end of line; blank lines are ignored.
- Each non-blank line has the form `<directive> <target>`, where `<directive>`
  is one of `stay`, `moves`, `adl-hook` (`09` §3.1, WP-178 ruling 4). Any other
  directive (including the withdrawn `stay-namespace` and `allow-overload`) is
  a parse error: `policy: <trimmed-line>: unknown entry`, where `<trimmed-line>`
  is the trimmed line text with any `#` comment stripped.
- Leading `::` on `<target>` is stripped. `stay <namespace>::*` (`09` §3.1) is
  accepted and canonicalised with plain C++ identifier validation on
  `<namespace>`; any other `*` outside a function parameter list is a parse
  error.
- Duplicate `(directive, target)` entries, unknown directives and missing
  targets are parse errors naming the 1-based line number.
- Parsed entries are sorted canonically by `(kind, target)`, so policy line
  order does not affect the basis digest.

## 8. The declared writer (WP-197, M4-V1; trusted base)

`slip_reduce::declare_writer` is the **one** writer of a migration's declared
changes (`09` §12.1): from a basis, the names of its entities and the run's
files, the `Declared` that `slip verify` uses and the `slip declare` lines
(`spec/verify.md` §2.3) that render it. No other code writes `kept`,
`existing` or `existing_local` for a migration. It depends on model types only
(no Kiln, no transform host).

### 8.1 The names reader (`entity_names`)

`entity_names(shards, blobs) -> Result<EntityNames, NamesError>` streams the
basis's shards once and reads each distinct fact blob once, as the fold does
(§4.1): each shard must be a `Map` shard with no error status and a section 40;
every shard has the same rule; no observer twice; every blob's content digest
is the one section 40 names. From kind 1 rows it takes each entry's
`(kind, name)` (program-wide entries by key, local entries by
`(raw key, file)`), and from kind 5 rows each resident's, in the same two
classes. **A key (or `(key, file)`) given two different `(kind, name)` by two
rows fails closed**: `names: two_names: <key> [in <file>] is `<a>` and `<b>``
(`NamesError::TwoNames`). These are `slip_digest::display_name`'s names: the
writer uses them for the `two_names` check and its diagnostics only. **No line
is written from them**: a line's text is the records' §6.1 name the resolver
gives (§8.4).

### 8.2 Input and refusals (`write`)

`write(basis, names, files, collisions, resolver) -> Result<DeclaredLines,
WriteError>` takes `Basis { root, stay_set, residents }`
(`Basis::of(&FoldOutput)`), the names of §8.1, the run's `Ownership`,
`Collisions`, and the `LineResolver` of §8.4. `Collisions::Checked(
CheckedCollisions)` is S5's complete list for this basis (`list()`:
`Collision { mover, resident }`, `mover` in the stay set's key space,
`resident` a raw key; empty: S5 ran and found none). **Only `slip_reduce`
builds a `CheckedCollisions`** (its field is private): WP-196's fold produces
it when S5 lands; until then no product code can, and the writer refuses every
basis with both residents and movers (`collisions_not_checked`). Tests build
one with `CheckedCollisions::unproven_for_tests` (cargo feature `testing` of
`slip_reduce`, a dev-dependency only). `NotChecked` says S5 did not run.

The **movers** are every ownership entry of the names not in the stay set
(program-wide by key, local by `local_unit_key(key, file)`). `kept` is the
basis's `StaySetPart.kept` (§4.3) and the raw keys of its `local_kept`.
`existing` and `existing_local` are `ResidentsPart`'s two lists. The writer
writes nothing, and names the cause, when:

| Cause | When |
|---|---|
| `bad_rule` | the root's rule does not validate |
| `part_mismatch` | a part's content digest is not the root's, or a part fails its invariants |
| `names_mismatch` | the names were read from other observers or another rule than the root's; one kept or resident key has two names in two files |
| `no_name` | a key to be written has no name in the facts |
| `kept_beside_mover` | a kept key (program-wide, or the raw key of a local stayer) is also a mover's raw key, in any file. `Declared.kept` is raw keys, so keeping it keeps the mover, and moving it leaves the stayer counted: `spec/verify.md` §9.2 ("TU-local entities of one name") makes such a run stale whatever `kept` says |
| `collisions_not_checked` | the basis has residents and movers and `collisions` is `NotChecked` |
| `resident_collides_with_mover` | a `Checked` collision whose resident is listed and whose mover is not in the stay set (09 §12.1: the mover stays) |
| `resident_in_two_classes` | a resident key is in both `existing` and `existing_local` |
| `no_text` | the resolver has no text that names the key alone in the images its line is resolved in (§8.4): no unit of that key and kind there, or every name of it is also another unit's of the same kind, or a fallback key's |
| `name_not_writable` | the resolver's text is empty, has an end of line, or has leading or trailing blanks |
| `declared` | `Declared`'s own validation fails |
| `text_reads_back_wrong` | the text, read back through `slip declare`'s resolver (§8.4), is refused at a line, a `kept` or `existing` line names another key or kind or other local entries than the writer's, or the whole text reads back to another `Declared` (no line) |

### 8.3 The lines and their order

```
# slip declare lines of the migration basis <root digest> (WP-197); ...
relocate <from> => <to-prefix> :: <to-leaf>        (`=> :: <leaf>` when the prefix is empty)
kept <name>                                        one per kept raw key, by text
existing <name>                                    one per resident raw key, by text
```

Each `<name>` is the resolver's text for the key (§8.4): a record's
`spec/verify.md` §6.1 name in the images the line is resolved in, the
post-images under the rules for `kept` (so a kept function whose parameter
moves is `legacy::takes(acme::Mv)`), the pre-images for `existing`. It is
written `[<kind>] <name>` when units of other keys or kinds have the same name,
or the text starts with `[`. The run's files are not lines: they are
`DeclaredLines::args()`, `--owned p`, `--readonly p`, `--rebuilt p` in that
order. `DeclaredLines::declared()` is the `Declared` built from keys: the rule
`undoing_rule(rule)` (`spec/verify.md` §2.1: the post-image key `acme` to the
pre-image `legacy`), `kept`, `existing`, `existing_local`, and the files;
`changed`, `created` and `removed` empty. **`declared` is authoritative.**
`DeclaredLines`'s fields are private: `declared()`, `checked_text()`,
`files()`, `args()` and `declared_as()` read it, and only `write` makes one.

### 8.4 The resolver, and every line read back

`LineResolver` is `slip declare`'s resolver over the run's images:
`entity(set, key, kind) -> Result<LineEntity { kind, with_kind, text }, _>`
names an entity (`set`: `PreImages` for `existing`, `PostMapped` for `kept`),
and `read_back(text) -> Result<ReadBack { declared, lines }, ReadBackError {
line, detail }>` reads a text as `slip declare` does. The product's is
`slip_cli::declare::readback::Readback::new(pre, post, post_mapped, facts)`,
over the records and facts `slip declare` reads (`spec/exec.md` §8.8; `post`
only when a `relocate` line names a parent, `post_mapped` under the rule and
the basis's `existing` lists). It uses `slip declare`'s own functions:
`entity` takes the least §6.1 name of a record of that key and kind that no
record of another key and the same kind has (and no record of it with a
fallback key), with the kind when records of other kinds have it too;
`read_back` is `read`, `resolve_with` and `finish`, and each `kept` and
`existing` line resolved alone as those functions resolve it (`kept` in the
post-images under the rules, `existing` in the pre-images, with its local
entries).

**The writer reads back every line it writes.** After the text is built, it is
read through `resolver.read_back`; every `kept` and `existing` line must name
exactly the key and kind it was written for (and, for a local resident, its
`(key, file)` entries), and the whole text must read back to `declared`
(files aside). Any difference refuses the basis with `text_reads_back_wrong`,
naming the line. So the writer never returns a text that resolves to anything
other than the writer's entities: `checked_text()` has been read back. A name
that cannot be written so (no record names the key alone, or `slip declare`
refuses the line, as it refuses an `existing` line for an entity a read-only
file declares) is refused, never written.

The read-back needs the records of every observer at once, as `slip declare`
does (which takes at most 64 observers): for M4-C1 at scale it is to be run
over the basis's observers in bounded groups or by a merged index (open).

### 8.5 The interface for 08 (`declared_as`)

`DeclaredLines::declared_as(EntityRef) -> Option<DeclaredAs { declaration,
line, text }>` says whether an entity is declared `Relocated`, `Kept` or
`Existing`, and by which line of `checked_text()` (from 1).
`EntityRef::Key(k)` takes a pre-image key: `Kept` if `k` is in `kept`, else
`Existing` if in `existing`, else `Relocated` (the `relocate` line) if `k` is a
mover or the key of `from` itself, else `None`. `EntityRef::Local { key, file
}` takes a raw key and a file: `Existing` if `(key, file)` is in
`existing_local`, else `Relocated` if it is a local mover, else `Kept` if the
raw key is kept, else `None`. **`None` means unknown, and the consumer must
refuse**: no line is known to declare the entity. That covers a dependency's
entity in every observer that declares it, an entity the basis does not have,
and entities the facts do not list though the `relocate` line relocates them:
nested namespaces under `from`, using-declarations and their shadows,
using-enums, namespace aliases and using-directives
(`declared_as_unknown_for_what_the_facts_do_not_list`). API-R1a's
`expect_relocated`, `expect_kept` and `expect_existing` call it; the answer is
a function of the `DeclaredLines` alone.

### 8.6 Indeterminate units

The writer has no input from the verify job and passes the existing lists
through unchanged: when either is non-empty and the existing probe aborts for
an entity of a unit, the unit is indeterminate in `slip verify` (`spec/verify.md`
§2, the existing probe, WP-144), never `Verified`, whatever the lines say, and
the run is not verified (`probe_abort_indeterminate`: one observer of two
aborts, the other verifies).

## Tests

- `crates/slip_model/tests/migrate.rs` — reader guards and round trips for
  `FactBlob`, all seven built-in fact kinds (kind 7's cross-row rule included), unknown future fact kinds, shard
  sections 40 (`facts`) and 41 (`consulted`), `BasisRoot` (`BASI`), all four
  basis parts, `Policy::parse`, `BasisLookup`, and unlisted section ids `35..=39`.
- `crates/slip_reduce/tests/fold.rs` — fold engine unit tests, fixed-point S7
  chains, pluggable `FoldRule` extensibility, `basis_stale` checks,
  consulted-entry negative-lookup remapping, and the 2,400-shard / 3,000-blob
  cost-guide benchmark plus lazy per-file part loading verification.
- `crates/slip_refactor/tests/relocate_fold.rs` — end-to-end multi-observer C++
  parsing, raw fact extraction, blob deduplication (`facts-blob-written-once`)
  and fold tests covering every named test of WP-175.
- `crates/slip_reduce/tests/declare_writer.rs` — the writer over synthetic
  bases (S4 and S5 reasons, refusals, names, order, and the read-back's
  refusals through a fake resolver).
- `crates/slip_cli/tests/declared_writer.rs` — WP-197's named tests over real
  sources: facts, fold, names, writer (through `slip declare`'s resolver),
  the lines read back through `slip declare`, and the run's `slip verify`.

## Open questions

- When WP-150 stage 3's ownership join lands on `main`, `ownership` folding in
  `slip_reduce::fold` can consume the shared join helper directly without
  changing `FactBlob` or shard section 40.
- S4 (ADL preservation) and S5 (destination collision detection) will plug into
  `FoldRule` and add fact kinds `>= 8` in later M4 packages without altering
  the formats specified here.
