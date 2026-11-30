# Namespace migration: raw facts, fact blobs, the fold engine and the basis

> Status: draft. Introduced by work package WP-175 (M4-F2); extended by WP-192 (M4-S0), WP-193 (M4-M1a), and WP-195 (M4-R1a).
> Design rationale: `docs/design/09-namespace-migration.md` §3.1–§3.5, §4, §5.1–§5.2, §5.5, §6.2, §8, §9.1–§9.4, §11.1–§11.3 and §14.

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
| 6 | For built-in kinds `1..=6` and `16..=28`, `row.payload` satisfies that kind's decoder and invariants | `Malformed` |
| 7 | For unknown kinds (`7..=15` and `>= 29`), `row.payload` is accepted verbatim | — |

Rule 7 guarantees forward extensibility: later packages add new fact kinds in
the same shard section and the same `FactBlob` format (`format = 1`) with no
version change to existing blobs.

### 2.2 Built-in fact kinds (`1..=6`)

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
                  flags:          u8               bit 0 `dependency`: 0 = owned/rebuilt, 1 = dependency (S1);
                                                   bit 1 `not_unit`: 1 iff the entity is not its own namespace-scope unit;
                                                   bit 2 `has_unit`: 1 iff `unit` follows (only with bit 1);
                                                   bits 3..7 zero (malformed otherwise)
                  unit:           digest           present iff bit 2: the fold key of the unit whose text writes the entity
                  name:           str              non-empty qualified display name
                  namespace_path: list<bytes>      enclosing namespace path (components non-empty, no NUL)
```

At least one of `entities` or `local` must be non-empty.

`is_unit` (bit 1 clear) holds iff the entity is its own namespace-scope unit
(`09` §2): `false` for a class member the digest lists, such as a member
specialisation (`template <> template <> int S<int>::mt<int>(int)`), a member
partial specialisation or a member deduction guide, whose unit is its class.
It is decided by the extractor, which sees the declaration, so the fold's
mover check (§4.3) needs no rule by kind (WP-175 fix round 7, SF-G2). A blob
written before the bit reads every entry as a unit (bit 1 clear), the
conservative reading: such an entry is checked. A member of a namespace-scope
anonymous union or struct (an `IndirectField`, `static union { int au; };`)
is no unit: its unit is the outermost anonymous record's, and it is listed
although Kiln marks it implicit (WP-175 fix round 8, SF-H1). An entity first
declared at block scope (`extern int x;` or `int h();` in a function body) is
a member of the innermost enclosing namespace and **is** its own unit, in
every observer whatever the declaration order (fix round 8, MF-H1; round 7
made it no unit, which tied it to its function in one translation unit only).

An entry that is no unit of its own carries, when the extractor can key it, the
unit whose text writes it (`unit`, the fold key `unit_key` gives: raw for a
program-wide unit, `local_unit_key` for a TU-local one): an anonymous union's
member, its outermost anonymous record; a member specialisation, its class. The
fold applies a policy entry naming the entity to that unit, and keeps the entity
on its unit's side (§4.2, §4.3; WP-175 fix round 9, SF-I2). A blob written
before the field has no `unit`; a policy naming such an entry still fails
`unit_unknown`.

#### Kind 2 — `defined` (`FACT_KIND_DEFINED`)

Records functions and variables with external linkage under `from` (excluding
builtins and template patterns) declared in owned (non-read-only) files (S2).
The pattern of a namespace-scope function template or variable template (not a
member's, not a hidden friend's) is recorded, keyed by its template: a template
declared only (`template <class T> int tf(T *);`, `template <class T> extern int
vt;`, defined and explicitly instantiated in a library not rebuilt) is in
`declared_only` whether or not an observer instantiates it, and one whose
pattern has a body (or initialiser) is `defined` (WP-175 fix round 9, from
WP-197; before, only its used instantiations recorded it, so S2 held it in the
runs that used it only).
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
appear more than once. Every owned opening whose path is **not** under `from`
is recorded as a view with `in_included_root == true` and no members or
barriers, wherever its encloser is written (WP-175 fix round 7, MF-G2): in
an includer (`namespace other { #include "x.h" }`), in the same file under
`#ifdef` or `#if` or through a macro (`#ifdef O namespace other { #endif
namespace legacy {`), or a root `namespace legacy` present in one reading
only (`#ifdef O namespace legacy { #endif namespace detail {`: the other
reading's path holds no `legacy` at all). The same text may be under `from`
in another reading, and an edit made for that reading would break this one;
the fold sees the readings disagree (§4.4). An opening whose path is empty
(file scope) is no view. An opening's `in_included_root` is read through the
linkage specifications and `export` blocks under `from` that enclose it: an
opening in `v.h` included inside `extern "C++" { … }` in the root is in an
included root, as it is when `v.h` is included directly in the root (WP-175
fix round 8, SF-H2). A unit under `from` written in this file
outside every opening under `from` (a qualified file-scope declaration:
`template <> struct legacy::P<int> { … };`, an explicit instantiation) is
listed in `outside`: status `outside_opening` (`09` §5.1 M7). An entity
tied to a class by a friend-first declaration (`09` §7 U4) is recorded as a
member at each of its class's spans (and in `outside` with a class there).
So is an entity under `from` declared by a **block-scope** `extern` variable
or function declaration (WP-175 fix round 8, MF-H1): such a declaration
names a member of the innermost enclosing namespace and its declarator
cannot be qualified, so the entity is recorded at each span of the unit
whose text writes the declaration (the namespace-scope unit of its function:
a class for a member function or a local class's, the function template for
its pattern; for a lambda's body, the unit of the closure's owner, a
namespace-scope variable it initialises or a function whose default argument
it is; WP-175 fix round 9, MF-I1: for a closure owned by a template
parameter, a default template argument of a type, non-type or template template
parameter, the template it parameterises, walked out through a template
template parameter's own parameters; for one owned by a function parameter, its
function), and tied to that unit (kind 4). A block-scope declaration in a lambda
owned by no declaration (a `static_assert`'s) fails the extract closed
(`unit_unknown: … is declared at block scope in a lambda owned by no
declaration …`), and so does every case where the target is known and the tie
cannot be recorded (fix round 9): the unit whose text writes the declaration is
not under `from`, or either end has no unit key (a requires-clause's closure:
its template is an `unrecognised` barrier and has none), or the declaration is in
no file (`unit_unknown: … is declared at block scope, and {cause}, so its tie to
the unit whose text writes the declaration cannot be recorded …`); none is a
silent skip.

**Elaborated-type-specifier first declarations (WP-175 fix round 9, MF-I2).** A
class first declared by an elaborated-type-specifier inside another declaration
(`struct C { struct F *p; };`, `int use(struct F *);`, `Box<struct F>`, a base
specifier, a friend declaration, an alias, a variable's initialiser) is a member
of the enclosing namespace whose text lies inside that declaration: it is
recorded at the enclosing unit's spans, never at its own, and tied to that unit
both ways (kind 4), as a friend-first class is (`09` §7 U4). `typedef struct F
*FP;`, `typedef struct F F;` and a return type (`struct F *get();`) share their
declaration's span already and are unchanged. Every friend-first and
elaborated tie is expanded to a fixed point (a hidden friend's block-scope
declaration reaches the class through the friend; fix round 9, SF-I1). The
extract then checks each opening's member spans: two that overlap without being
equal fail it closed (`unit_unknown: overlapping_members: in {file} (namespace
{path}), the member spans … overlap without being equal …`), since no wrap may
land inside another declaration:

```
MembersFact      := openings: list<NamespaceOpening>   strictly ascending by (open_offset, namespace_path, in_included_root)
                    outside:  list<digest>             strictly ascending; at least one of `openings` and `outside` non-empty
NamespaceOpening := namespace_path:    list<bytes>     non-empty; components non-empty, no NUL
                    flags:             u8              bit 0 `is_inline`; bit 1 `owned_macro`; bits 2..7 zero (malformed otherwise)
                    open_offset:       uv              file byte offset of opening start
                    body_lo:           uv              byte offset immediately after `{`
                    body_hi:           uv              byte offset of `}`
                    close_offset:      uv              byte offset immediately after `}`
                    members:           list<MemberUnit>      strictly ascending by (lo, hi, key)
                    barriers:          list<MemberBarrier>   strictly ascending by (lo, hi, kind)
                    has_skipped_group: bool            true iff a skipped conditional group lies at member level
                    in_included_root:  bool            true iff the enclosing root opening under `from` is in an includer file
                    unkeyed:           list<UnkeyedUnit>     strictly ascending by (lo, hi, name, cause)

MemberUnit    := lo: uv, hi: uv, key: digest           body_lo <= lo < hi <= body_hi
UnkeyedUnit   := lo: uv, hi: uv, name: str, cause: str body_lo <= lo < hi <= body_hi; name non-empty
MemberBarrier := lo: uv, hi: uv, kind: BarrierKind     body_lo <= lo <= hi <= body_hi
BarrierKind   := directive = 1 | include = 2 | macro_expansion = 3 | unrecognised = 4 | skipped_group = 5
               | foreign_opening = 6
```

Offsets must satisfy `open_offset <= body_lo <= body_hi <= close_offset`.

`owned_macro` (WP-175 fix round 9, N3): some of the opening's tokens (its name,
its braces) are written by a macro, and every such token is spelled in an owned
file (an owned `#define BEGIN_NS namespace legacy {`, `09` §9.3 row 1). It is
and-ed over the inclusions with one view. A blob written before the bit reads
`false` (byte `0` or `1`, as the boolean `is_inline` was).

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

**Foreign declarations of every kind (WP-175 fix round 7, MF-G1).** The
rule above applies to every declaration written at namespace scope under
`from` whose text spans inclusions, not to namespaces only: a linkage
specification or `export` block (`lopen.h` = `extern "C++" {`), a class or
an explicit or partial specialisation whose body is opened in one file and
closed in another (`sopen.h` = `template <> struct P<int> {`), or opened in
the opening's file and closed in a `.inc` it includes. Such a declaration is
a **foreign row**: its enclosing opening carries a `foreign_opening`
barrier at its home span, the units written in it are recorded there and
never at their own spans, and with no enclosing opening the extract fails
closed (`unit_unknown: owned unit … is written in {a namespace, a linkage
specification, an export block, a declaration} whose text is not within
one inclusion of one file …`). The test is uniform: either end of the
extent or of the body in another inclusion than the other, so a
declaration whose two ends are reached through the same `#include` is
foreign too (conservative: its root is kept whole).

**Linkage blocks (WP-175 fix round 7, SF-G1).** A linkage specification
or `export` block written inside an opening under `from` (`extern "C" {
… }`, `extern "C++" inline int cf() { … }`, `export { … }`) is one member
of that opening: every unit in it, the units of namespaces written inside
it included, is recorded at the block's span (or at the `#include`
directive's range when the block is in an included file), and a namespace
written inside it is no opening of its own. One span holding a stayer and
a mover then refuses `include_split` (§4.4, the one-text guard) and pins
the block's movers: the block moves or stays whole and no wrap lands
inside its braces. A block whose span is a macro expansion carries a
`macro_expansion` barrier; one holding no unit carries an `unrecognised`
barrier.

**Units with no unit key (WP-175 fix round 10).** A declaration under `from`
whose namespace-scope unit has no unit key is text the fold cannot track: no
member row names it, so its block's text carries it wherever the block goes,
and no requalification can follow it. Two kinds are told apart by the
digest's answer (`Keys::key_id`):

- **Content-keyed or no unit** (`static_assert`, a using-directive, `asm`, a
  using-enum, a friend declaration's own row): text with no uses by name. It
  carries an `unrecognised` barrier (a `macro_expansion` one when a macro
  writes it) at its span and moves with its block, as before.
- **Untrackable** (`NoKey::Indeterminate`: a function or class template whose
  requires-clause holds a lambda gives `unaccounted key/cycle`; or a TU-local
  unit whose declaration is in no file): a unit with uses by name that no key
  can follow. It carries the same barrier **and** an `UnkeyedUnit` entry at
  the same span, with its display name and the cause.

Every path that records units does this, at the span it records units at:
a direct member, a member in a member-level `#include`d file (the
directive's range), a unit of a nested namespace from an `#include` or one
macro invocation, a unit of a linkage or `export` block (the block's span,
beside its keyed units), a unit of a foreign row (its home span), an
explicit instantiation in a member-level `#include`d file (each directive's
range). A friend-first entity with no key, declared in a class with one, is
an `UnkeyedUnit` at each of the class's spans (its text is the class's); a
keyed friend-first entity of a class with no key is recorded as a member at
each of the class's spans, so it stays with the pinned class. A unit written
outside every opening (a qualified explicit instantiation at file scope)
records nothing for it: its entity's declaration, inside an opening, carries
the entry and pins that opening's root, so the qualified name stays right.
The fold's handling is §4.4 (`unkeyed_unit`).

**Completeness (WP-175 fix round 7, SF-G2).** Every declaration under
`from` written in an owned file is recorded, per translation unit, in one
of these ways, or the extract fails closed:

1. as a member of an opening, at its own span (a direct member, a member
   reached through a member-level `#include` or one macro invocation);
2. as a member at a home span with a barrier (a foreign row, a linkage
   block, an `#include`, a macro expansion);
3. in `outside` (status `outside_opening`, `09` §5.1 M7);
4. not at all, because it is no unit of its own and its unit is recorded
   by 1–3 (a class member, an anonymous union's member, a local class or
   variable, a template's pattern, an enumerator, a parameter); an entity
   declared by a block-scope `extern` or function declaration is its own
   unit and is recorded by its tie, at its writer's spans (fix round 8);
5. otherwise the extract fails with `unit_unknown: unit … under --from is
   declared in owned file … but is recorded as no member of any opening and
   not as outside one; its text could not be moved or kept`.

The check runs after the members of every opening are collected: every
declaration row of `decl_extents` under `from` in an owned file that is its
own namespace-scope unit and has a unit key must have that key among the
TU's recorded members or `outside`. It catches, for example, an owned header
included inside a read-only file's `namespace legacy { #include "y.h" }`:
`y.h`'s units are under `from`, written in an owned file, and inside no
opening of an owned file. The fold's mover check (§4.3) stays as the second
line across translation units.

*Version rule (fix round 10).* `NamespaceOpening.unkeyed` is a new field
inside `FACT_BLOB_FORMAT` 1, after `in_included_root`, and
`BlockRefusalKind` gains `unkeyed_unit = 3`; the format number is not bumped
(WP-175 is unreleased, so no blob of format 1 was written by a released
extractor without the field). A blob written before the field does not
decode under this reader (the count is missing: truncated, malformed), and a
reader that predates code 3 rejects a basis part that carries it (`unlisted
BlockRefusalKind value`), so neither misreads the other.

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
`from` (written to the file of the friend declaration), and (fix round 8,
MF-H1) one edge `dependent = entity, primary = writer` for each block-scope
`extern` variable or function declaration of an entity under `from`, in every
translation unit that has one, whatever the declaration order (`writer` as in
kind 3; written to the file of the block declaration). The fold's S7 iff
gives the pair one disposition across translation units; the tie guard
(§4.3) checks both ends:

```
PrimariesFact := links: list<PrimaryLink>   non-empty; strictly ascending by (dependent, primary)
PrimaryLink   := dependent: digest
                 primary:   digest          dependent != primary
```

*Version rule (fix round 8).* The block-scope tie is a new use of the
existing `PrimaryLink`, and the `is_unit` and anonymous-union changes are in
what the extractor writes, not in the encoding: no new field or code, and
`FACT_BLOB_FORMAT` is not bumped (WP-175 is unreleased, so no blob of format
1 was written by a released extractor without them).

*Version rule (fix round 9).* `OwnershipEntry`'s `has_unit` bit and `unit`
field (kind 1) and `NamespaceOpening`'s `owned_macro` bit (kind 3) are new in
`FACT_BLOB_FORMAT` 1, which is not bumped (WP-175 is unreleased). A blob
written before them reads as it did (no `unit`; `owned_macro` false, the
refusing reading). A reader that predates them rejects a blob that sets them
(the bits were reserved zero, malformed), so it fails closed rather than
misread one. The elaborated and fixed-point ties are new uses of the existing
`PrimaryLink` and member rows.

#### Kind 5 — `existing` (`FACT_KIND_EXISTING`)

Records **owned** entities already declared under `to` (residents, `09` §2 —
read-only dependency declarations under `to` are excluded), partitioned by
`Keys::is_program_wide` (`spec/landed/digest/WP-144.md`, evaluated on the
entity's representative declaration):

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

### 2.3 Survey raw fact kinds (`16..=28`, WP-192)

WP-192 reserves fact kinds `16..=31` and defines kinds `16..=28` (leaving
`29..=31` spare). Every row is a pure raw function of one translation unit, the
migration rule and the file ownership classes; none is ever filtered by a stay
set or policy in map. All rows live in per-file `FactBlob`s referenced by shard
section 40 (`facts`), with the per-TU directive table (kind `22`) stored in the
TU's canonical main file blob.

#### Kind 16 — `signatures` (`FACT_KIND_SIGNATURES`)

Owned non-member functions (and function templates) under `from` with their
parameter types' associated classes, enumerations and namespaces (`09` §3.3, §4 S4).

```
SignaturesFact := entries: list<SignatureEntry>  non-empty; strictly ascending by `key`
SignatureEntry := key:              digest
                  name:             str          non-empty unqualified name
                  is_operator:      bool
                  is_hidden_friend: bool
                  namespace_path:   list<bytes>  non-empty
                  assoc_unknown:    bool
                  assoc_entities:   list<digest>       strictly ascending
                  assoc_namespaces: list<list<bytes>>  strictly ascending
```

#### Kind 17 — `adl_uses` (`FACT_KIND_ADL_USES`)

ADL-only calls and non-member operator uses in an owned file with their
associated sets (`09` §3.3, §4 S4(b), §11.1 operator bridges).

```
AdlUsesFact := uses: list<AdlUseEntry>  non-empty; strictly ascending
AdlUseEntry := callee:           digest
               callee_name:      str          non-empty display name
               is_operator:      bool
               how:              AdlUseHow    adl = 1 | both = 2 | unqualified = 3
               op_spelling:      str          non-empty iff `is_operator == 1`
               assoc_unknown:    bool         when 1, `assoc_entities` and `assoc_namespaces` are empty
               assoc_entities:   list<digest>       strictly ascending
               assoc_namespaces: list<list<bytes>>  strictly ascending
```

#### Kind 18 — `names` (`FACT_KIND_NAMES`)

Written first identifiers in an owned file outside any local scope, plus
declarations and closure edges in `--to` and its inline/using-directive closure
(`09` §3.3, §6.2 R5, S5). At least one list is non-empty.

```
NamesFact       := written:       list<WrittenIdent>     strictly ascending by `ident`
                   dest_decls:    list<DestDecl>         strictly ascending
                   dest_closures: list<DestClosureEdge>  strictly ascending
WrittenIdent    := ident: bytes, contexts: list<list<bytes>>  non-empty, strictly ascending
DestDecl        := ns_path: list<bytes>, ident: bytes, kind: DestDeclKind, is_inline: bool
DestDeclKind    := namespace = 1 | function(digest) = 2 | greedy_template(digest) = 3 | other = 4
DestClosureEdge := from_ns: list<bytes>, to_ns: list<bytes>   from_ns != to_ns
```

`is_inline == 1` is permitted only when `kind == namespace`.

#### Kind 19 — `root_entities` (`FACT_KIND_ROOT_ENTITIES`)

Entities declared under `from` in this file and first identifiers written in a
context whose chain already holds `to` (`09` §3.3, S5, R11, §11.1). At least
one list is non-empty.

```
RootEntitiesFact := entities:          list<RootEntityEntry>  strictly ascending by (key, unit, ident)
                    dest_chain_writes: list<DestChainWrite>   strictly ascending
RootEntityEntry  := key: digest, unit: digest, kind: KeyKind, ident: bytes,
                    name: str, namespace_path: list<bytes>,
                    is_hidden_friend: bool, is_defined: bool
DestChainWrite   := ident: bytes, is_readonly: bool, is_adl_call: bool
```

#### Kind 20 — `shadows` (`FACT_KIND_SHADOWS`)

Non-global scopes enclosing an owned file that declare `from[0]` or `to[0]`
(`09` §3.3, R10 (c5)).

```
ShadowsFact     := entries: list<ShadowEntry>  non-empty; strictly ascending
ShadowEntry     := ident: bytes, scope_kind: ShadowScopeKind
ShadowScopeKind := namespace = 1 | class = 2 | function = 3 | other = 4
```

#### Kind 21 — `directives` (`FACT_KIND_DIRECTIVES`)

Owned `using namespace` directives nominating a namespace under `from` (`09`
§3.3, §7 U1).

```
DirectivesFact := entries: list<DirectiveEntry>  non-empty; strictly ascending by (file_offset, unit_pos)
DirectiveEntry := file_offset: uv, unit_pos: uv, scope: DirectiveScope,
                  nominated: list<bytes>, reached: list<digest>,
                  before_sample: list<digest> (<= 8), has_more_before: bool
DirectiveScope := namespace(list<bytes>) = 1 | block(end_unit_pos: uv >= unit_pos) = 2
```

`has_more_before == 1` requires `before_sample.len() == 8`.

#### Kind 22 — `directive_table` (`FACT_KIND_DIRECTIVE_TABLE`)

One per translation unit (stored in the TU's canonical main file blob,
referenced by shard section 40), built in **one single pass** over the TU's
tokens regardless of the number of directives (`m4.s0.directive_table_passes == 1`).

```
DirectiveTableFact  := files:   list<path>                 non-empty; each is_file_path
                       idents:  list<bytes>                non-empty
                       entries: list<DirectiveTokenEntry>  non-empty; strictly ascending
DirectiveTokenEntry := unit_pos: uv, file_idx: uv (< files.len()),
                       lo: uv, hi: uv (lo < hi),
                       ident_idx: uv (< idents.len()),
                       tier: TokenTier, class: DirectiveTokenClass
TokenTier           := tier0 = 1 | tier1 = 2 | tier2_owned = 3 | tier2_readonly = 4 | tier3_or_x = 5
DirectiveTokenClass := declaring_name = 1 | member_access = 2 | local_scope = 3
                     | reference(digest) = 4 | dependent = 5
```

#### Kind 23 — `macro_names` (`FACT_KIND_MACRO_NAMES`)

Macro definitions whose body names `from` or an entity under `from` (`09` §3.3,
§11.1 macro audit).

```
MacroNamesFact    := macros: list<MacroNameEntry>  non-empty; strictly ascending by (def_lo, def_hi, name)
MacroNameEntry    := name: bytes, def_lo: uv, def_hi: uv (def_lo <= def_hi),
                     is_readonly: bool, is_crossing: bool,
                     body_tokens: list<MacroBodyToken>,
                     expansion_count: uv, expansions: list<MacroExpansionObs>
MacroBodyToken    := lo: uv, hi: uv (lo < hi), spelling: bytes
MacroExpansionObs := referents: list<digest>, context_unit: opt<digest>, qualified: bool
```

#### Kind 24 — `aliases` (`FACT_KIND_ALIASES`)

Owned namespace aliases targeting a namespace under `from` (`09` §3.3, §7 U3).

```
AliasesFact := aliases: list<AliasEntry>  non-empty; strictly ascending by (lo, hi, name)
AliasEntry  := name: bytes, lo: uv, hi: uv (lo < hi), target: list<bytes>, reached: list<digest>
```

#### Kind 25 — `uncovered` (`FACT_KIND_UNCOVERED`)

Emitted for **every** owned file read by an observer — even with an empty
`ranges` list — so the fold's per-file intersection drops any byte range that
at least one observer parsed (`09` §3.3, §9.4, §11.1).

```
UncoveredFact  := entered_only_via_readonly: bool
                  ranges: list<UncoveredRange>  strictly ascending by (lo, hi, cause); may be empty
UncoveredRange := lo: uv, hi: uv (lo < hi), cause: UncoveredCause,
                  context_unit: opt<digest>, tokens: list<bytes> (strictly ascending)
UncoveredCause := skipped_group = 1 | unsubstituted_arg = 2 | unexpanded_macro = 3
```

#### Kind 26 — `strings_rtti` (`FACT_KIND_STRINGS_RTTI`)

Unproved string literals spelling `from`, `typeid(...).name()`,
`__PRETTY_FUNCTION__`, and dynamic symbol lookups (`dlsym` / `dlvsym` /
`GetProcAddress` / `SearchForAddressOfSymbol`) in an owned file (`09` §3.3, §11.1).

```
StringsRttiFact  := entries: list<StringsRttiEntry>  non-empty; strictly ascending by (lo, hi, kind)
StringsRttiEntry := lo: uv, hi: uv (lo <= hi), line: uv (>= 1), col: uv (>= 1),
                    kind: StringsRttiKind, text: str (non-empty)
StringsRttiKind  := string_literal = 1 | typeid_name = 2 | pretty_function = 3 | symbol_lookup = 4
```

#### Kind 27 — `readonly_refs` (`FACT_KIND_READONLY_REFS`, WP-192 deliverable 2)

Per read-only file, raw references to entity keys under `from` (unfiltered in
map; filtered to movers only in the fold for report section 1 `closure`).

```
ReadOnlyRefsFact := refs: list<ReadOnlyRefEntry>  non-empty; strictly ascending by (key, line, col)
ReadOnlyRefEntry := key: digest, name: str (non-empty), line: uv (>= 1), col: uv (>= 1)
```

#### Kind 28 — `generated` (`FACT_KIND_GENERATED`)

Per rebuilt (`--rebuilt`) file, raw classification input for report section 6
(`generated`, `09` §10, §11.1).

```
GeneratedFact := opens_root: bool, included_in_root: bool,
                 mentions_root_qualifier: bool,
                 referenced_keys: list<digest> (strictly ascending)
```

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
- An entity whose display name has no qualifier before its parameter list
  (an entity first declared at block scope: `x`, `h()`, as clang's qualified
  name prints it; `slip_digest::display_name` is unchanged, digests depend on
  it) is indexed under its `namespace_path`-qualified name only
  (`legacy::x`, `legacy::h()`), so `stay legacy::x` names it (WP-175 fix
  round 8, SF-H3). A bare `stay x` or `moves x` never names it, even when
  no other entity is called `x` (fix round 9, SF-I3).
- `stay <path>::*` matches every entity whose `namespace_path` has `<path>` as
  a prefix.
- A matched entity that no observer saw as its own unit and whose ownership
  entries name its unit (§2.2, kind 1: an anonymous union's member) resolves to
  that unit: the entry applies to the unit, and the fold output's `notes` say so
  ("policy: stay legacy::au: `legacy::au` is a member of unit …; the policy
  applies to the unit"; none for `<path>::*`). It never fails the fold (WP-175
  fix round 9, SF-I2).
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
     its class (`09` §7 U4), and an entity declared at block scope and its
     writer (§2.2, kind 3; fix round 8), are linked the same way. A key that already stays
     for any reason gets no `S7Primary` from a neighbour (so a specialisation
     held by S2 that pulls its primary in is `[S2DeclaredOnly]`).
   - **Pluggable `FoldRule::step_stay`**: each registered rule inspects the
     current stay set and returns `(key, reason)` pairs to add.
   Stop when a full iteration adds no `(key, reason)` pair.
6. **Tie guard (`friend_first_declaration`, `09` §7 U4; WP-175 fix round 5)**:
   after the fixed point, every `PrimaryLink` (a friend-first tie, a
   block-scope tie or an S7 link; the fold does not tell them apart) has both
   ends staying or both moving; otherwise the fold fails closed with
   `FoldError::FriendFirstDeclaration` (`fold: friend_first_declaration: tie
   … (a friend-first or block-scope declaration, or an S7 link) has one end
   staying and one moving`).
   S7's iff makes this unreachable; it is the guard for a fold that would not
   hold it.
7. **Members follow their units (WP-175 fix round 9, SF-I2)**: an entity no
   observer saw as its own unit, whose ownership entries name its units (§2.2,
   kind 1), stays (`S7Primary`) iff its units do, whatever keeps them (S3
   through a policy naming it or the unit, S6, S7), so its uses keep their
   spelling with its text; units on both sides fail the fold closed
   (`FriendFirstDeclaration`, the member as `dependent`). Such an entity needs
   no `MemberUnit` of its own when all its units have one.

The `kept` (program-wide) and `local_kept` (TU-local `(raw_key, file)`) lists
in `StaySetPart` are the stay set minus every entity that is a dependency
entity in *every* observer that declares it (`ever_dependency && !ever_owned`),
regardless of any other stay reasons. Every owned stay-set key (i.e. every key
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
text. Every kind is checked (WP-175 fix round 7, SF-G2): an entity is
exempt only when no observer's ownership entry has `is_unit` (§2.2, kind
1), that is a class member whose unit is its class (`template <> template
<> int S<int>::mt<int>(int)`, a member partial specialisation, a member
deduction guide) or an anonymous union's member; an entity first declared
at block scope is its own unit and is checked (fix round 8). This is the
second line:
the extract's completeness check (§2.2, kind 3) fails a translation unit
closed first, for units of every kind.

### 4.4 Block dispositions (M1–M3), refusals and file-byte runs

For each owned namespace opening `(file, open_offset)` merged across all
observers (union of `members`, union of `barriers`, union of `unkeyed`, OR of `has_skipped_group`,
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
  `include_split` pinning the movers at that span. A linkage block's units
  share its span (§2.2, kind 3, WP-175 fix round 7), so a stayer in it pins
  its movers here: the block is kept whole. (`09` §5.3 names this
  refusal `linkage_block`; it has no `BlockRefusalKind` code of its own.)
- Mixed member-level macro expansion -> `macro_body` pinning its movers.
- Owned included file with `in_included_root == true` and `Mixed` disposition,
  OR any non-`AllStayers` block whose observers disagree on
  `(namespace_path, in_included_root)` (the views of every inclusion, views
  outside `from` included) -> `include_split` pinning the block's subtree
  movers across every view.
- Macro-written braces (`body_lo == open_offset` or `body_hi == close_offset`)
  on a `Mixed` block or a root `AllMovers` block -> `macro_body` recorded on
  the block's **root opening**, pinning the root opening's subtree movers and
  suppressing partial wraps along the ancestor chain (`09` §5.3). Not a root
  `AllMovers` block whose `owned_macro` holds in every reading (§2.2, kind 3):
  an owned `#define BEGIN_NS namespace legacy {` is renamed through the macro
  body's vote (`09` §9.3 row 1), so its blocks of movers refuse nothing, and
  one of stayers is `AllStayers` and refuses nothing as before (WP-175 fix
  round 9, from WP-193's review p05). A `Mixed` block written by an owned
  macro is still refused: its wraps would spell the chain the expansion
  opened, which the fold does not build (a limit; `09` §9.3 row 1 wraps it).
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
  - an opening of its subtree carries a `foreign_opening` barrier (MF-F1;
    from fix round 7 a foreign row of any kind, MF-G1): the fold does not
    see the foreign declaration's braces, so no wrap can be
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
- **Unit with no unit key** (WP-175 fix round 10, §2.2 kind 3): an opening
  whose merged `unkeyed` list is non-empty keeps its name, and so does its
  root (a wrap reopens the old name only around stayers, and a renamed
  ancestor renames the block). The root refuses `unkeyed_unit` at
  `(open_offset, close_offset)` pinning its subtree movers, and no block of
  its subtree has runs; once they are pinned the root's subtree is
  `AllStayers` and the unit keeps `legacy::…` with its uses. When the root's
  subtree holds no mover (every unit already stays, or the opening holds the
  unit alone, or a skipped group makes it `Mixed` with no mover) no refusal
  is recorded and the root is kept whole, as under "Empty pin sets". This is
  per root block, whatever its disposition (`AllMovers` or `Mixed`): the
  extract does not fail, and the other units of the block follow the
  pinned-block rules (their uses requalify to `legacy::…`; a tie or policy
  that cannot then hold fails as it would for any pin). In every fold, for
  each such root, the output's `notes` hold one line per unit: `block
  {file}@{open_offset}..{close_offset}: refuse(unkeyed_unit): `{name}` at
  {lo}..{hi} has no unit key ({cause}); the block keeps its name`, and
  `unkeyed_blocks` counts the roots (the plan's count; nothing writes it to
  a shard counter).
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
BlockRefusalKind := include_split = 1 | macro_body = 2 | unkeyed_unit = 3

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

## 8. Refusal pin sets (shard section 46 and EDTS section 3)

Every `refuse` claim written by a namespace migration carries a **pin set**:
the set of unit keys whose staying would cure the refusal, or the empty list
(`pin none`, `09` §11.3, meaning incurable). Neither shard section 32 (`edits`)
nor EDTS sections 1–2 change payload; pin sets are carried in companion
critical sections:

- **Shard section 46** (`pins`, `spec/model.md` §8; moved from 44 after WP-180
  fix round 4 took 44 for `ownership_pending` and WP-189 fix round 3 took 45
  for `relaxed`): phase `map`, status `ok`,
  present only with `edits` (32) when `failure` is absent, required whenever
  section 41 (`consulted`) is present and `edits` carries any `Refuse` claim,
  and omitted when empty.
- **Edit-set section EDTS 3** (`pins`, `spec/edits.md` §6): optional critical
  section, omitted when empty so edit sets without pin sets keep their exact
  bytes and content ids.

### 8.1 Binary and JSON encoding

Both sections carry the same canonical payload:

```
Pins     := list<PinEntry>        non-empty; strictly ascending by `site`
PinEntry := site: PinSite
            pins: list<KeyId>     strictly ascending (empty = `pin none`, incurable)
PinSite  := tag = 0, place: Place           range site (edits.claims / set.refusals)
          | tag = 1, site:  InsertSite      insertion site (insertions.claims / insertions.refusals)
```

Ordering on `PinSite`: `Range(file, lo, hi)` sorts before `Insert(file, at, side, rank)`;
within each variant, lexicographically by all fields.

In JSON (`sections.pins`):

```json
[
  {
    "site": { "range": { "file": 0, "lo": 16, "hi": 24 } },
    "pins": ["<64-hex-key>"]
  },
  {
    "site": { "insert": { "file": 0, "at": 42, "side": "before", "rank": 0 } },
    "pins": []
  }
]
```

### 8.2 Reader guards (invariants)

Checked in order:

**Shard section 46 (`pins`)**

| # | Rule | Offset | JSON path |
|---|---|---|---|
| 1 | `phase` is `map` | first byte of payload | `sections.pins` |
| 2 | `status` is `ok` | first byte of payload | `sections.pins` |
| 3 | `edits` (section 32) is present and `edits.failure` is absent | first byte of payload | `sections.pins` |
| 4 | `entries` is non-empty | first byte of payload | `sections.pins` |
| 5 | each `entry.site` is within `edits.files` (`Place`: `lo <= hi <= size`; `InsertSite`: `at <= size`) | `site` tag byte | `sections.pins[i].site` |
| 6 | `entries` strictly ascending by `site` | entry's first byte | `sections.pins[i]` |
| 7 | each `entry.pins` strictly ascending | offending digest | `sections.pins[i].pins[j]` |
| 8 | every key in `entry.pins` is a subject of `edits.subjects` | offending digest | `sections.pins[i].pins[j]` |
| 9 | bijection with `edits`: every `entry.site` has a `Refuse` claim in `edits.claims` or `edits.insertions`, and every such `Refuse` claim has a pin entry | `site` tag byte, else payload start | `sections.pins[i].site`, else `sections.pins` |
| 10 | when section 41 (`consulted`) is present and `edits` (`failure` absent) has any `Refuse` claim in `edits.claims` or `edits.insertions`, section 46 (`pins`) MUST be present | first byte of `edits` payload | `sections.pins` |

**Edit-set section EDTS 3 (`pins`)**

| # | Rule | Offset | JSON path |
|---|---|---|---|
| 1 | when section 3 is present, `entries` is non-empty | first byte of payload | `sections.pins` |
| 2 | each `entry.site` is within `set.files` | `site` tag byte | `sections.pins[i].site` |
| 3 | `entries` strictly ascending by `site` | entry's first byte | `sections.pins[i]` |
| 4 | each `entry.pins` strictly ascending | offending digest | `sections.pins[i].pins[j]` |
| 5 | every key in `entry.pins` is a subject of `set.subjects` | offending digest | `sections.pins[i].pins[j]` |
| 6 | every `entry.site` names a site refusal in `set.refusals` (`file` present) or `insertions.refusals` | `site` tag byte | `sections.pins[i].site` |

### 8.3 Join in reduce

When `slip_reduce::reduce` reads map shards carrying section 46 (`pins`), it
attaches each shard's pin set for a `Refuse` claim to that claim's site key
(in both range and insertion streams). Joining `Refuse` claims over observers
combines their pin sets per site as a commutative, associative join:

- An empty pin set (`Some([])`, `pin none`) means **incurable** and **absorbs**
  in the join: `Some([]) ⊕ Some(x) = Some([])` and `Some(x) ⊕ Some([]) = Some([])`.
  Block-level and block-name refusals never emit an empty pin set (when an
  observer sees no local movers at an uneditable block name, it writes `keep`,
  §9); empty pin sets are reserved for genuinely incurable refusals (such as
  `nested_opening`, `operator_unknown`, or R5).
- Two non-empty pin sets union: `Some(a) ⊕ Some(b) = Some(a ∪ b)`.
- `Some([])` (`pin none`) remains distinct from `None` (absent pin set, e.g.
  from a non-migration shard): `Some(x) ⊕ None = Some(x)`, `None ⊕ None = None`.
  While `09` §11.2's text output renders both absent and empty pin sets as
  `pin none`, `--format json` and `EDTS` JSON (`sections.pins`) keep the two
  distinct (an absent pin set omits the entry/section; an empty pin set writes
  `"pins": []`).
- A refusal dropped because its subject was unselected is not emitted into
  EDTS 3. When no surviving refusal carries a pin set, EDTS 3 is omitted.

## 9. Map-phase block dispositions and renames (M1–M6)

Under a folded `BasisRoot` (`§5`), `slip_refactor::relocate::blocks::plan_blocks`
(invoked through `plan_unit` and `MigrateClaimBuilder`) visits every owned
`namespace` opening whose `path_with_anon == rule.from` and consults
`BasisLookup::block_decision(file, open_offset)` and `BasisLookup::is_stay(key)`
for every unit in the opening's subtree — recording every positive and negative
lookup into shard section 41 (`consulted`):

- **Unrecorded / cross-file openings (`09` §5.3)**: an owned opening under
  `rule.from` with no basis decision (including an opening whose braces span
  `#include` files) is never skipped silently. If its subtree holds movers, it
  emits `refuse(include_split)` (`Reason::IncludeSplit = 24`) at the opening's
  anchor pinning those movers; if no movers remain, it writes `keep` at the
  name token if editable.
- **Basis block-level refusals (`decision.refusals`)**: when `needs_rename` is
  true (`AllMovers` or `Mixed`), every block-level refusal recorded by the fold
  (`lo == open_offset`) is emitted as `refuse(include_split)`,
  `refuse(macro_body)`, or `refuse(unkeyed_unit)` (`Reason::UnkeyedUnit = 26`)
  at the opening's anchor with its basis pins (every pin registered in
  `edits.subjects`).
- **Multi-component `--to` openings (`Reason::NestedOpening = 25`)**: when the
  replaced tail has more than one component (`--to acme::v2`) and `needs_rename`
  is true, `inline` openings and openings carrying written attributes (`[[...]]`,
  empty `[[]]`, GNU `__attribute__`, or macro-expanded attributes in the opening
  header; excluding out-of-header `#pragma` attributes) are refused with
  `Reason::NestedOpening` and `pin none` at the opening's anchor. Valid
  multi-component replacements are built as structured pieces (`Piece::Identifier`
  interleaved with `Piece::Literal("::")`), never string-joined code.
- **M1 (`BlockDisposition::AllMovers`)**: emits `replace` at the root opening's
  name token (`ext.name`) with structured name pieces and `subjects` equal to
  the sorted mover keys in the opening's subtree (never naming any stayer).
  Both `namespace legacy {` and nested-form `namespace legacy::a::b {` share
  `open_offset` on their root component (`kiln/spec/ast.md` §19.4); nested
  openings inside a renamed block (`path_with_anon != rule.from`) receive no
  edit.
- **M2 (`BlockDisposition::AllStayers`)**: emits no replacement, and emits a
  `keep` vote at the root name token (`09` §3.4).
- **M3 rename half (`BlockDisposition::Mixed`)**: renames the root opening's
  name token exactly as M1; stayer wraps are planned separately by M4-M1b
  (WP-194).
- **M5 and M6**: out-of-line declarations at another scope (`void
  legacy::C::f() {}` at global scope) receive no block wrap or block rename
  (their qualifier is rewritten by R3 / M4-R1a). Directives, using-declarations,
  using-directives, namespace aliases, unnamed namespaces, and `extern "C"`
  linkage specifications inside a renamed opening move with it as bytes.
- **Refusals of a block name (`09` §9.1–§9.3, §11.2)**:
  - An owned macro body (`#define NSNAME legacy` in an owned file) votes
    (`replace` when `AllMovers`/`Mixed`, `keep` when `AllStayers`) at the macro
    body's `legacy` token with `tiers::T2` (`spec/edits.md` §4.7, `09` §9.3 row 1).
  - A read-only macro body (`MacroBody`), a macro argument / crossing token
    (`Crossing`), or any other uneditable name token on a block that needs
    rename checks the observer's local `mover_keys`: when non-empty, it refuses
    with `Reason::MacroBody` / `Reason::Crossing` (etc.), anchored at the
    outermost macro invocation in the expanding file (`09` §11.2), pinning
    `mover_keys` (strictly excluding stayers); when local `mover_keys` is empty,
    it writes `keep` instead so no empty-pin block refusal is emitted and
    multi-round `--pin` converges.

### 9.1 Counters (`m4.m1a.*`)

Map shards emitted by M4-M1a record five deterministic counters (registered
here per `spec/model.md` §8):

| Counter | Definition |
|---|---|
| `m4.m1a.openings` | Owned root namespace openings (`path_with_anon == rule.from`) inspected by `plan_blocks` in this observer |
| `m4.m1a.renamed` | Tier-0 `replace` claims emitted for root namespace openings |
| `m4.m1a.kept` | `keep` votes emitted (tier-0 M2 `AllStayers`, empty-mover unrecorded openings, and empty-local-mover uneditable block names) |
| `m4.m1a.macro_votes` | Tier-2 `replace` or `keep` votes emitted at owned macro-body tokens |
| `m4.m1a.refused` | `refuse` claims emitted by `plan_blocks` (basis block refusals, unrecorded `include_split`, `nested_opening`, and read-only/crossing block-name refusals) |

## 10. Requalification rule engine: ordinary lookup and dependent interim (M4-R1a, WP-195)

`crates/slip_refactor/src/requalify/` provides one caller-agnostic Rust rule
engine (`09-namespace-migration.md` §17.1 row 6, shared with future `08`
`spell`/`requalify`) that decides, for one written reference, its Kiln `Unit`,
and a `BasisLookup`, whether to keep the name, replace the whole written name
with one `Piece::Spelled { key, text }` (R12), or refuse it with a reason and
§11.3 pin set.

### 10.1 Engine interface

- `RequalifyEngine::new(unit, rule, ownership, keys, basis, subject_path, capture, directives, aliases)`
  constructs the memoised per-unit engine over one Kiln parse (`ParseOptions::
  written = true`, `pp_record = true`).
- `decide_resolved(&mut self, &ResolvedRefInput) -> Result<Decision, String>`
  and `decide_dependent(&mut self, &DependentRefInput<'_>) -> Result<Decision, String>`
  evaluate one written reference into `Decision::{NotApplicable, Skip, Keep {
  vote, macro_keeps }, Replace(Replacement), Refuse(Refusal)}`.
- External basis-backed policies are injected through narrow traits with no
  knowledge of the caller:
  - `CaptureSource` (`capture_status(file, ident) -> CaptureStatus::{Free,
    MergeOnly, Captured}`, `root_shadowed(file, root_ident) -> bool`) for R5 /
    R10 (wired to WP-196's fold capture set by M4-C1; no product path may pass
    an empty-capture double).
  - `DirectiveSource` (`directive_decision(udir_decl) -> DirectiveDecision::{
    Untouched, Retargeted, Paired}`) for U1 / R2(c).
  - `AliasSource` (`alias_post_target(alias_decl) -> Option<Vec<Vec<u8>>>`) for
    U3 / R3.
- Every stay-set lookup goes through `BasisLookup::is_stay` (binary search over
  the sorted stay set, never a linear scan), recording both positive and
  negative lookups into shard section 41 (`consulted`).
- `plan_requalify` drives the engine over all written references and dependent
  names of a unit, emitting claims and pin sets into `MigrateClaimBuilder`
  alongside `plan_blocks` in `plan_unit`.

### 10.2 Implemented rules (`09-namespace-migration.md` §6.2, §8, §9.1–§9.2, §11.2–§11.3)

- **NNS splitting**: Pure namespace / namespace-alias `Role::Nns` entries are
  qualifier components of the reference they qualify (never edited
  independently); non-namespace `Role::Nns` entries (classes, enums, templates,
  typedefs, e.g. `legacy::C` in `legacy::C::f()` or `Traits` in
  `Traits<Mine>::v`) are evaluated as written references in their own right.
- **R1 (`09` §6.2 R1, tested before R12)**: Any reference whose whole-name
  location is read-only (file class `ReadOnly` or per-inclusion read-only
  reading of an owned header) is never edited. Local-scope / `Member` /
  `Injected` / `Builtin` and stayer referents are skipped; a moving referent
  emits `refuse(not_owned)` anchored per `09` §11.2 with pin set `{E}`.
- **R2(0) (`09` §6.2 R2(0))**: A name found in a local scope
  (`FoundScope::Local(_)` — block, parameters, class or base, template
  parameters, lambda, enumeration, designator, label) is kept immediately with
  **no capture test and no side test**.
- **R2(d) (`09` §6.2 R2(d))**: `Lookup::Member`, `Lookup::Injected`, and
  `Lookup::Builtin` are kept without qualification.
- **First-identifier capture test (`09` §6.2 R2, R5)**: For non-local ordinary
  lookups, the first written identifier is checked against `CaptureSource`:
  - `MergeOnly` exempts a namespace qualifier component (`sub::x`), never a
    non-namespace entity (`Cls::k`, unqualified `f`).
  - A leading `::` bypasses first-identifier capture.
- **R2(a) (`09` §6.2 R2(a))**: A qualified name is kept iff its first
  identifier is not captured and every namespace / namespace-alias component of
  its qualifier resolves post-image to `home(E)`'s path (honouring written
  inline namespaces, U1 directives on the first component, and U3 aliases).
- **R2(b) (`09` §6.2 R2(b))**: An unqualified name found in an enclosing
  namespace (ignoring compiler-synthesised implicit `UsingDirective`s for
  unnamed/inline namespaces) is kept iff its first identifier is not captured
  and either `E` is outside `rule.from` or `E` and `ctx(p)` end on the same
  side (`ent.moves == cinfo.moves`).
- **R2(c) (`09` §6.2 R2(c))**: An unqualified name found through a written
  using-directive `U` is kept iff its first identifier is not captured and
  `home(E)` is nominated post-image by `U` (or U1's retargeted/paired
  directive) from a scope that still applies.
- **R3 (`09` §6.2 R3, MF9)**: A qualified name that fails R2(a) is respelled
  from `home(E)`'s path (keeping written inline namespaces and any written
  leading `::`). A U3-valid leading alias component is kept when free; a
  relative leading-component drop is preserved only when the remaining first
  identifier is not captured and names the same post-image namespace; otherwise
  written from the root with R10 leading `::` when the root identifier is
  shadowed/captured. Global-scope entities (`::Y::X`) carry leading `::`.
- **R4 (`09` §6.2 R4)**: An unqualified name that fails R2 is always written
  from the root using named, non-inline namespaces only (unnamed namespaces
  omitted; inline namespaces omitted on unqualified inputs; never relative),
  with R10 leading `::` when the root identifier is shadowed/captured (or
  `::name` for global-namespace entities).
- **R7 (`09` §6.2 R7)**: `Role::Redecl`, `Role::Elaborated`, `Role::SpecTarget`,
  `Role::Base`, and `Role::Designator` flow through the same R1–R4/R12 rules.
  (`Role::Operator`, `Role::UdSuffix`, `Role::UsingDirective`,
  `Role::UsingDecl`, `Role::NamespaceAlias` return `NotApplicable` for M4-R2 /
  M4-R4.)
- **R8 & R12 (`09` §6.2 R8, R12, §9.1–§9.2)**: Every edit covers the whole
  written name (`[whole_lo, name.hi)`, including leading `::` and all namespace
  qualifier tokens) as one `Piece::Spelled { key, text }` where `key` is the
  referent's pre-image `KeyId` (`Keys::key_id(written::origin(unit, referent))`,
  verified by `slip_digest::spelling::check_spellings`). A multi-token name
  whose tokens cross tiers or macro boundaries is `refuse(crossing)` only when
  it needs an edit (silent when R2 keeps it; tested after R1 and before R8).
  Tier 0, tier 1 (excluding stringised / paste-operand parameters, which refuse
  `pasted` per `09` §9.1), and owned tier 2 macro-body references are editable;
  read-only tier 2 (`macro_body`), tier 3 (`pasted`), and tier X (`crossing`,
  `not_a_file`, `directive`, `rebuilt`, `file_recoded`) refuse with §11.3 pins.
- **R9 interim (`09` §6.2 R9, `Reason::Dependent = 40`)**: A dependent name
  with no definition-context found set, an empty found set, or whose found set
  all passes R2 is kept (no refusal). Otherwise, in a read-only file it emits
  `refuse(not_owned)` (R1, pinning the moving members of the found set); in an
  owned file it emits `refuse(dependent)` (`Reason::Dependent = 40`) pinning
  the moving members of the found set plus `ctx(p)`'s unit if `ctx(p)` moves
  (or the moving members of the found set alone when qualified).
- **`keep` votes (`09` §3.4)**: Every kept reference whose referent, enclosing
  context, or first identifier is of interest writes a `keep` claim covering
  the whole written name; kept qualified references whose qualifier components
  lie in an owned macro body also emit tier-2 `keep` votes on those components
  so conflicting macro-body edits contest cleanly.

### 10.3 Counters (`m4.r1a.*`)

| Counter | Definition |
|---|---|
| `m4.r1a.references_examined` | Resolved written references examined by `plan_requalify` (excluding `NotApplicable` roles/NNS namespace components/ADL-only rows) |
| `m4.r1a.keeps_written` | `keep` vote claims written by `plan_requalify` (primary whole-name votes plus tier-2 macro-body qualifier keep votes) |
| `m4.r1a.edits_written` | `replace` claims (`Piece::Spelled`) written by `plan_requalify` |
| `m4.r1a.refusals_written` | `refuse` claims written by `plan_requalify` (`not_owned`, `crossing`, `macro_body`, `pasted`, `dependent`, etc.) |
| `m4.r1a.dependents_examined` | Dependent written names examined by `plan_requalify` |

## 11. `slip migrate survey` and the survey report (M4-S0, WP-192)

### 11.1 Subcommand and flags

```
slip migrate survey (--db <path> | --db <name>=<path>)… | --plan <id-or-path>
     --owned <path>… [--readonly <path>…] [--rebuilt <path>…]
     --from <namespace> --to <namespace> [--policy <file>]
     [--store <dir>] [--relative-to <dir>] [--format text|json]
     [--only <substring>…] [--limit <n>] [-j <n>]
```

`slip migrate survey` runs **round 0 alone**:

1. Parses `--from` and `--to` (`MigrateRule::parse`, status 2 on invalid names)
   and, when `--policy` is given, parses the policy file before opening the
   store or parsing any observer (status 3, `slip: policy: <trimmed-line>: unknown entry`).
2. Builds or loads the plan and checks whether round-0 shards in `--store` are
   reusable (same `plan_id`, `files_id`, rule, tool versions, all selected
   shards `Status::Ok` with all referenced blobs present and all recorded inputs
   and negative inputs unchanged on disk). Because raw facts never depend on
   the policy or stay set, editing `--policy` and re-running reuses round-0
   shards without re-parsing.
3. Otherwise runs `Phase::Map` round 0 in parallel workers, extracting raw facts
   (`1..=6` and `16..=28`) in the same closure as the semantic digest walk,
   publishing content-addressed `FactBlob`s, and writing shard section 40
   (`facts`) plus two counters:
   - `m4.s0.fact_bytes`: total encoded payload bytes of fact kinds `16..=28`
     emitted for the observer,
   - `m4.s0.directive_table_passes`: number of passes made to build the TU's
     directive table (always `1`).
4. Streams round-0 shards to write `<store>/census.json` (`format: "slip.census.v1"`,
   matching WP-166), folds raw facts with `SurveyCollector` into `<store>/basis.0`
   (failing with status 3 and `slip: policy: <directive> <target> names no entity`
   if any policy entry matches nothing), scans owned roots on disk for C/C++
   files no observer read, and prints the 12-section report to stdout.

### 11.2 Report sections and JSON format (`slip.survey.v1`)

The report prints 12 sections in fixed order and headings (`09` §11.1):

| # | Heading | JSON key | Status in M4-S0 |
|---|---|---|---|
| 1 | `## 1. closure` | `closure` | complete (read-only users of movers + owned files entered only via read-only) |
| 2 | `## 2. stay set` | `stay_set` | S1, S2, S3, S5 (WP-196), S6, S7 complete; S4 prints `pending M4-R2` |
| 3 | `## 3. declared, never defined` | `declared_never_defined` | complete (S2 functions/variables + unimplemented classes) |
| 4 | `## 4. collisions` | `collisions` | complete (WP-196: both declarations, files, and owning unit for hidden friends) |
| 5 | `## 5. macro audit` | `macro_audit` | complete (owned macros with vote status, crossing macros, read-only macros naming owned entities) |
| 6 | `## 6. generated` | `generated` | complete (`fragment`, `requalify`, `opens_root` for `--rebuilt` files) |
| 7 | `## 7. uncovered` | `uncovered` | complete (per-file intersection across observers, directory byte/range totals, raw-token affected identifiers, unread owned files on disk) |
| 8 | `## 8. strings, RTTI, symbols` | `strings_rtti_symbols` | complete (`string_literal`, `typeid_name`, `pretty_function`, `symbol_lookup`) |
| 9 | `## 9. operator bridges` | `operator_bridges` | complete (moving owned enums used with staying dependency operators + suggested `using` bridge) |
| 10 | `## 10. ADL watch list` | `adl_watch_list` | complete (WP-196: R11 arriving moving functions matching destination ADL call names) |
| 11 | `## 11. census` | `census` | complete (WP-166 census summary + `m4.s0.*` totals) |
| 12 | `## 12. estimate` | `estimate` | complete (per-directory and total movers, stayers, expected edits, expected refusals) |

`--format json` emits a single deterministic JSON object with `"format": "slip.survey.v1"`,
`"from"`, `"to"`, `"basis"` (64-hex root digest), `"observers"`, and the 12 section
keys above. Both text and JSON outputs are byte-for-byte deterministic across `-j 1`
and `-j N`.

## 12. Capture sets, operator capture sets, R5, R10, R11 and S5 (M4-R1b, WP-196)

WP-196 uses fact/basis-row kinds `56..=59` (within its reserved block `56..=63`)
and counter `m4.r1b.capture_entries`; no new shard/EDTS/BASI section or `Reason`
code is added.

### 12.1 Raw fact kind 56 — `s5_decls` (`FACT_KIND_S5_DECLS`)

Emitted per file during round-0 raw fact extraction (`survey_names.rs`) without
consulting the policy or stay set:

```
S5DeclsFact := movers:     list<S5MoverDecl>  strictly ascending by (key, unit, ident)
               dest_names: list<S5DestName>   strictly ascending by (ns_path, ident, func_key, name)
                                              at least one of movers/dest_names non-empty

S5MoverDecl := key:                digest
               unit:               digest         enclosing namespace-scope unit (owning class for hidden friends, enum for unscoped enumerators)
               namespace_path:     list<bytes>    non-empty; components non-empty, no NUL
               ident:              bytes          non-empty, no NUL
               name:               str            non-empty qualified display name
               func_relocated_key: opt<digest>    Some(K_post) for functions/function templates; None otherwise
               is_hidden_friend:   bool

S5DestName  := ns_path:  list<bytes>   non-empty; under --to
               ident:    bytes         non-empty, no NUL
               func_key: opt<digest>   pre-image KeyId for functions/function templates; None otherwise
               name:     str           non-empty display name (for survey §4)
```

`movers` records ONLY namespace-level declarations under `--from` (direct
namespace members, hidden friends whose semantic context is the namespace,
unscoped enumerators, anonymous-union `IndirectField`s, and block-scope
`extern`/function declarations; never class members, scoped enumerators, local
types, template patterns, or template instantiations/specialisations).
`func_relocated_key` relocates the function's `Key` parent from `namespace_path`
to `rule(namespace_path)` (preserving `Parent::CLinkage` and the discriminator
`disc`, which agrees with `slip_digest` post-image keys for every non-colliding
parameter type under S5).

### 12.2 Per-file basis extension rows (kinds 57–59)

Stored inside `FileBasisPart::extensions` (`09` §3.3, §14.3 — sharded by file,
never per-observer or global across unrelated observers). Omitted when empty.

- **Kind 57 — `capture(F)` (`BASIS_KIND_CAPTURE`, `CapturePart`)**:
  ```
  CapturePart  := entries:        list<CaptureEntry>  strictly ascending by ident
                  shadowed_roots: list<bytes>         strictly ascending; non-empty plain idents (R10)
                  arrivals:       list<ArrivalEntry>  strictly ascending by ident (R11)
                                                      at least one of the three lists non-empty
  CaptureEntry := ident: bytes   plain C++ identifier (operator spellings rejected!)
                  flags: u8      bit 0 HAS_NAMESPACE; bit 1 HAS_FUNCTION;
                                 bit 2 HAS_GREEDY_TEMPLATE; bit 3 HAS_NON_FUNCTION;
                                 bit 4 FROM_ARRIVAL; bit 5 FROM_SHADOW;
                                 bit 6 MERGE_ONLY; bit 7 reserved zero
  ArrivalEntry := ident:  bytes              plain C++ identifier
                  movers: list<ArrivalMover> non-empty, strictly ascending by (unit, post_ns)
  ArrivalMover := unit:    digest
                  post_ns: list<bytes>       destination namespace path under --to
  ```
  Computed per owned file `F` as the union over **only the observers that read `F`**
  of:
  - **(c1)** identifiers written in moving contexts of `F` that are declared in the
    new-chain closure (`rule(ns)` and every merged nested namespace prefix, walking
    inline namespace children and `using namespace` directives);
  - **(c2)** declaration kind flags (`HAS_NAMESPACE`, `HAS_FUNCTION`,
    `HAS_GREEDY_TEMPLATE`, `HAS_NON_FUNCTION`) for R5 and M4-R2 R6a (ii);
  - **(c3)** R11 arrivals (`FROM_ARRIVAL` + `arrivals` entries with arriving
    mover units and post-image namespaces) for identifiers written in non-moving
    destination-chain contexts of `F` (`DestChainWrite`);
  - **(c4)** after a new directive (U1, M4-R4): **left empty in WP-196**;
  - **(c5)** R10 shadowed roots (`FROM_SHADOW` + `shadowed_roots`) from
    `ShadowsFact` and from any declaration (including namespaces) of `from[0]` or
    `to[0]` in the new-chain closure of `F`.
  - **`MERGE_ONLY`** (bit 6): set iff the identifier is declared in (c1) ONLY as a
    direct non-inline namespace in a new-chain namespace (not a closure edge, not
    any non-namespace kind, not a root name `from[0]`/`to[0]`, not an arrival, and
    not a shadow).
  - Operator spellings (`operator+`, `operator==`, `operator""_x`, etc.) are NEVER
    stored in `CapturePart` (enforced by reader guard `is_plain_capture_ident`).

- **Kind 58 — `opcapture(F)` (`BASIS_KIND_OPCAPTURE`, `OpCapturePart`)**:
  ```
  OpCapturePart  := entries: list<OpCaptureEntry>  non-empty, strictly ascending by name
  OpCaptureEntry := name:       bytes              identifier or operator spelling
                    namespaces: list<list<bytes>>  non-empty, strictly ascending destination ns paths
  ```
  Union over observers that read `F` of every greedy function template (at least
  one parameter whose type is a bare template type parameter `T` / `const T&` /
  `T&&`) declared in the closure of `F`'s moving new-chain namespaces or any
  moving associated entity's post-image namespace (`09` §6.2 R6a (iii), R6b (ii)).

- **Kind 59 — `opcapture_all(F)` (`BASIS_KIND_OPCAPTURE_ALL`, `OpCaptureAllPart`)**:
  ```
  OpCaptureAllPart := names: list<bytes>  non-empty, strictly ascending
  ```
  Union over observers that read `F` of every greedy function template declared in
  **any** destination namespace under `--to` or in its closure (`09` §6.2 R6b
  unknown-set interim).

### 12.3 S5 (`CaptureAndS5Rule`)

`slip_reduce::capture::CaptureAndS5Rule` implements `FoldRule`:
- In `step_stay` (iterated to fixed point alongside S7 in `fold_from_summary`),
  every moving candidate unit under `--from` is checked by every namespace-level
  name it declares (including hidden friends on classes and unscoped enumerators
  on enums):
  - functions and function templates match destination functions/function
    templates by relocated key (`func_relocated_key`), and match non-functions
    and namespaces by name;
  - non-functions match everything (functions, non-functions, namespaces) by name;
  - namespaces merge and never collide with destination namespaces.
- Colliding units receive `StayReason::S5Collision` (`collides`). Policy `moves`
  never overrides S5 (`09` §4, §10). S7 propagates `S5Collision` across template
  primaries, specialisations, deduction guides, friend-first ties, and block-scope
  ties in the same fixed point.
- Both declarations (with file paths and owning unit for hidden friends) feed
  survey Section 4 (`collisions`); arriving moving functions whose unqualified
  name matches a destination ADL call feed survey Section 10 (`ADL watch list`).

### 12.4 Engine wiring (R5, R10, R11) and counter

- `slip_refactor::requalify::BasisCaptureSource` lazily loads `BASIS_KIND_CAPTURE`
  (57) from `FileBasisPart`s, verifies each part's BLAKE3 content digest, and
  records `consult_file_ext_key(F, BASIS_KIND_CAPTURE)` for every positive and
  negative lookup into shard section 41 (`consulted`), so pin rounds remap
  observers whenever `capture(F)` changes.
- `plan_unit` constructs `BasisCaptureSource` directly (no test double on any
  product path) and emits shard counter `m4.r1b.capture_entries` (largest
  single-file `CapturePart::entries.len()` observed by the unit).
- **R5**: applies only when `ctx(p)` moves; `MergeOnly` exempts only a leading
  qualifier component naming a nested merging namespace strictly under `--from`
  (never global namespaces, never root `--from`, never classes or unqualified
  names).
- **R10**: whenever R3 or R4 writes a full-from-root path whose leading component
  `X` is in `shadowed_roots` or captured (`Captured | MergeOnly`) in `F`, Slip
  prepends `::`.
- **R11**: in a non-moving context whose chain already contains `--to` (resident,
  dependency code in `--to`, or code under `using namespace <to>;`), a non-global
  reference found outside `--to` whose first identifier matches arriving movers on
  that chain is respelled by R3/R4 in owned files (pinning those arriving movers)
  and refused with `refuse(not_owned)` pinning those arriving movers in read-only
  files.

## Tests

- `crates/slip_model/tests/migrate.rs` — reader guards and round trips for
  `FactBlob`, built-in fact kinds `1..=6`, unknown future fact kinds, shard
  sections 40 (`facts`) and 41 (`consulted`), `BasisRoot` (`BASI`), all four
  basis parts, `Policy::parse`, `BasisLookup`, and unlisted section ids `35..=39`.
- `crates/slip_model/tests/pins.rs` — binary/JSON round trips, byte
  preservation when absent, and a reader-guard row for every field of shard
  section 46 (`pins`) and edit-set section EDTS 3 (`pins`), including subject
  membership and missing-section-46 enforcement when section 41 is present.
- `crates/slip_model/tests/migrate_survey.rs` — round trips and per-field reader
  guards for all 13 WP-192 survey fact kinds (`16..=28`) plus forward
  extensibility (`7`, `29`).
- `crates/slip_model/tests/migrate_capture.rs` — round trips and reader guards
  for WP-196 kinds `56..=59` (`S5DeclsFact`, `CapturePart`, `OpCapturePart`,
  `OpCaptureAllPart`), including operator-name rejection in `CapturePart` and
  reserved flag-bit rejection.
- `crates/slip_reduce/tests/fold.rs` — fold engine unit tests, fixed-point S7
  chains, pluggable `FoldRule` extensibility, `basis_stale` checks,
  consulted-entry negative-lookup remapping, and the 2,400-shard / 3,000-blob
  cost-guide benchmark plus lazy per-file part loading verification.
- `crates/slip_reduce/tests/capture.rs` — WP-196 fold tests:
  `opcapture_greedy_template`, `opcapture_all_any_destination_namespace`,
  `capture_merge_only_row`, `s5_fixed_point_with_s7`, observer-order independence
  and observer-scoping, consulted remapping on R11 pin change, and survey S5 /
  collisions / ADL watch list output (text & JSON).
- `crates/slip_reduce/tests/pins.rs` — multi-observer pin-set join in
  `reduce`, absorbing `pin none` in both observer orders, absent vs empty
  distinction, unselected-subject refusal/pin dropping, and EDTS 3 omission.
- `crates/slip_reduce/tests/survey.rs` — 12-section report unit tests (text and
  `slip.survey.v1` JSON), census aggregation (`slip.census.v1`), closure mover
  filtering, cross-observer S2 exclusion, uncovered intersection, and content
  digest rejection for WP-192 blobs.
- `crates/slip_refactor/tests/relocate_fold.rs` — end-to-end multi-observer C++
  parsing, raw fact extraction, blob deduplication (`facts-blob-written-once`)
  and fold tests covering every named test of WP-175.
- `crates/slip_refactor/tests/relocate_blocks.rs` — M4-M1a block disposition
  and rename tests, W1–W4 and SF2 probes plus adversarial variants, owned vs
  read-only macro body votes/refusals, crossing refusals, two-observer identical
  claims, consulted negative-lookup remapping, and the in-process migration case
  driver (`tests/common/migrate_driver.rs`).
- `crates/slip_refactor/tests/requalify.rs` — M4-R1a requalification rule
  engine tests: all 30 `M4-R1a` + 7 `M4-M1a` `INDEX.md` cases (including
  `clang++-19` post-image compile checks and `slip_digest::spelling::
  check_spellings` trusted-base verification), `engine_every_lookup_consulted`,
  adversarial variant probes `V1`–`V12`, and the 300,000-reference cost-guide
  benchmark.
- `crates/slip_refactor/tests/capture.rs` — WP-196 (M4-R1b) end-to-end suite:
  all 22 `M4-R1b` `INDEX.md` cases (15 full byte-for-byte + `clang++-19` +
  `check_spellings`; 7 S5 mixed-wrap cases verified for `S5Collision`, `Mixed`,
  non-wrap equality, and split-block `clang++-19` + `check_spellings` twins),
  `relocated_func_key` bit-for-bit verification against `Keys::with_rules`, and
  adversarial variants `V1`–`V7`.
- `crates/slip_refactor/tests/relocate_survey.rs` — raw-fact invariance across
  all 13 survey fact kinds (`16..=28`) under differing policies/stay sets and
  `survey_directive_table_one_pass` (`m4.s0.directive_table_passes == 1`).
- `crates/slip_cli/tests/migrate_survey.rs` — end-to-end CLI tests for `basis.0`,
  `census.json`, shard section 40 and `m4.s0.*` counters, round-0 shard reuse on
  policy change, `--format json`, and both policy errors (exit status 3).
- `tests/transform/migrate/survey-*` — 20 non-`xfail` pipeline fixtures covering
  every report section (`survey-<section>`) and every named case of WP-192.
- `xtask/tests/corpus_survey.rs` — unit tests for `cargo xtask corpus survey`
  and the LLVM rung-1 owned set.

## Open questions

- When WP-150 stage 3's ownership join lands on `main`, `ownership` folding in
  `slip_reduce::fold` can consume the shared join helper directly without
  changing `FactBlob` or shard section 40.
- S4 (ADL preservation, M4-R2) and (c4) / U1–U4 (M4-R4) will plug into `FoldRule`
  and `RequalifyEngine` without altering the formats specified here.
