# Namespace migration: raw facts, fact blobs, the fold engine and the basis

> Status: draft. Introduced by work package WP-175 (M4-F2); extended by WP-193 (M4-M1a).
> Design rationale: `docs/design/09-namespace-migration.md` §3.2–§3.5, §4, §5.1–§5.2, §5.5, §8, §9.1–§9.3, §11.2–§11.3 and §14.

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
| 6 | For built-in kinds `1..=6` and `32`, `row.payload` satisfies that kind's decoder and invariants | `Malformed` |
| 7 | For other kinds (`kind >= 7`, not `32`), `row.payload` is accepted verbatim | — |

Rule 7 guarantees forward extensibility: later packages (M4-F3, M4-F5, …) add
new fact kinds (`kind >= 7`) in the same shard section and the same `FactBlob`
format (`format = 1`) with no version change to existing blobs.

Kind 32 (WP-193 fix round 2) rides rule 7 by design: a reader older than it
accepts the row verbatim and ignores it, so it neither fails on a blob that
carries one nor runs the destination checks (§4.6) that the row feeds. That is
the format's promise, not an oversight; a run is folded by one build, which
writes and reads its own rows. (Fix round 3 appended `openings` to the kind-32
payload; a fix-round-2 reader rejects such a row as `Malformed` under rule 6,
which fails closed. Kind 32 has not been released, so the format number is not
bumped.)

### 2.2 Built-in fact kinds (`1..=6`, `32`)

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
  key ‖ bytes(file))`; `09` §8), and
- every program-wide unit a friend tie (kind 4, WB4 and WJ3) names that no
  list above gives (a TU-local one is in
  `local` by the item above, a pattern's friend included), filed under the
  file of its declaration, `dependency` iff it is not owned (`Keys::owned`), as for any
  other entity (WP-175, WP-192 review C2). The case known to arise is a friend
  first declared in a class template's pattern, a partial specialisation's, or
  a class nested in one (WJ3, §2.2 kind 3): an entity of its own that the
  digest lists nowhere, since it is a pattern member. Its link to its class
  carries it into the stay set by S7 whenever the class stays; without an
  entry the fold reads it as owned (no observer says it is a dependency), so
  a hidden friend in a read-only class template (every std-like library has
  one) failed the WA3 guard below although it is read-only and stays with the
  rest of its class's text. With the entry it is a dependency, exempt from
  that guard; an owned one is recorded at its class's spans (kind 3, WB4) and
  meets it. Its display name is the pattern's (`legacy::get(const
  legacy::R<type-parameter-0-0> &)`), so a policy naming the function by its
  base name names it too, and pins its class.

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
function; WP-175 re-check l, N-L3: for a closure in a requires-expression
whose body is at namespace scope, `concept C = requires { [] {...}; };` or a
template's requires-clause, the walk does not stop at the body, which is no
declaration and has no key, but takes the outermost closure below it, whose
owner is the concept or template), and tied to that unit (kind 4). A block-scope
declaration in a lambda owned by no declaration (a `static_assert`'s) fails the extract closed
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
declaration's span already and are unchanged. The rule is the same when the
elaborated-type-specifier is a **redeclaration** (WP-175, WP-192 review C1): a
class first declared by a friend declaration (`struct A { friend struct MB;
friend unsigned enc(struct MB a); };`, LLVM's `Alignment.h`) is invisible to
ordinary lookup, so `struct MB` in `enc`'s parameter redeclares it, lexically in
the namespace but written by `A`'s text. Such a row is recorded at `A`'s spans and
tied to `A`, never at its own span. A friend declaration itself is no member of
the namespace (its lexical context is its class); the name it introduces enters
the members fact only through its class's spans (`09` §7 U4) and the
declarations of it written at namespace scope. Every friend-first and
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
  requires-clause holds a lambda gives `unaccounted key/cycle`, a class or
  variable partial specialisation whose requires-clause holds one
  `unsupported local/closure-owner`; or a TU-local unit whose declaration is
  in no file): a unit with uses by name that no key can follow. (N-J1, fix
  round 11: the last cause is not known to arise, since the declaration's
  file is that of its expansion location; it is kept and asserted
  unreachable in debug builds. Of the other `NoKey::Indeterminate` causes,
  `collision` does not arise under the extract's rule-free keys, which give
  every entity of a group the same key; `visibility_by_use` is a unit-stream
  cause, not a key's; `pending` has no production path; `error` needs an
  invalid declaration, and `undeclared_local` a local type no walk declares,
  which no probe of fix rounds 10 and 11 reached. Each is handled as the
  others are.) It carries the same barrier **and** an `UnkeyedUnit` entry at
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

**Ties to a unit with no key (WP-175 fix round 11).** Nothing may spell a
keyless unit (`09` §6: no spelled piece without a key), so text that would
need a respelling to follow it is tied to it instead and keeps its name with
it. A keyed partner is recorded as a member at each span of the keyless unit
(S6), where the keyless unit's `UnkeyedUnit` entry pins the root, so the
partner stays; when no opening of the translation unit holds the keyless
unit (it is written outside every opening, or in a file that is not owned),
the partner gets an `UnkeyedUnit` entry (the keyless unit's name and cause)
at each of its own spans instead, which pins its root. A content-keyed
partner gets an `UnkeyedUnit` entry at its own spans. The partners:

- **WJ1:** the keyed primary of a keyless explicit specialisation, partial
  specialisation (class or variable) or deduction guide (its declarator
  names the primary by its old path, in whichever opening it is written).
- **WJ2:** from Kiln's written-reference rows (entries, per-specialisation
  rows and definition-time found sets of dependent names): every unit holding
  a reference to a keyless unit that a namespace found (not a class, function
  or template scope) and that is unqualified, found by argument-dependent
  lookup (alone or with ordinary lookup), or qualified with a relative
  outermost component (unresolved, a namespace strictly inside `from`, or a
  namespace alias declared under `from`; a leading `::`, a class or the
  `from` root itself finds the same entity from anywhere). Also: for
  argument-dependent lookup, the unit holding each associated class or
  enumeration under `from` in the keyless unit's namespace (or an enclosing
  one), where a closure type, which is no unit, is held by the declaration
  owning its lambda (`inline auto mk = [] {...};`, `using L =
  decltype([] {...});`: fix round 12, WK1), through closure owners as for a
  reference's holder (past a requires-expression's body at namespace scope,
  as for a block-scope declaration above: re-check l, N-L3); every namespace alias declared under `from` that is a
  component of a qualified reference's qualifier, outermost to innermost
  (`L::rf`, `legacy::L::rf`; fix round 12, WK2: the alias moving would leave
  the tied user's spelling naming nothing. This tie only keeps the alias's
  unit with its user; the alias's target is decided by reach, below); the
  using-declaration (or
  using-enum) through which the name was found; the using-directive ordinary
  lookup took. A reference that no declaration holds
  (an opening's own text, such as an explicit instantiation of a function) is
  an `UnkeyedUnit` entry at the innermost member span holding its location.
- **WJ3:** a friend function or function template first declared in a class
  template's pattern (or a class nested in one) is its own entity, with a
  key no namespace-scope declaration shares; every namespace-scope function
  and function template of its name in its namespace is tied to the class
  (WB4, both ways; to a keyless class as a partner).

**Aliases and directives that reach a keyless unit (WP-175 re-check l,
WL1; the review of its follow-ups, WF1; the WP-192 review, WA3 and WA4).**
A keyless unit has no key, so a list of the keys reached through a namespace
alias or a using-directive cannot show it, and a rule that counts the keys
reached would see only the keyed units. So the facts carry flags, set by
**reach** (not by WK2's tie, which covers only aliases under `from` written
in a use's qualifier; the fields are WP-192's):

- the `aliases` fact (kind 24) **must** carry `reached_unkeyed` per alias:
  set when any unit reached through the alias has no unit key, a use held
  by an opening's text or by no unit included. Reach is credited to
  **every alias on the chain** (WA4): a use through `L2`, where
  `namespace L2 = L;`, reaches through `L2` and through `L`, and a
  directive whose nominated name is written through an alias credits its
  reached units, keyed or not, to that alias's chain. This holds for every
  alias U3 decides, also one outside `from` (`namespace GL = legacy::in;`
  at file scope);
- the `directives` fact (kind 21) **must** carry `reached_unkeyed`, set
  when any unit reached through the directive has no unit key, and
  `before_unkeyed`, set when a member of the nominated namespace declared
  before the directive has none (the bounded sample lists keys only).

The fold sets a flag when any observer does, and reads a set flag as
"reaches a stayer": a keyless unit's root is pinned, and nothing respells a
keyless name. `09` §7:

- **U3:** an alias with `reached_unkeyed` is decided "both" or "all stay",
  which gives the stayers' view, and R3 replaces the alias component for
  the keyed movers reached through it.
- **U1:** `reached_unkeyed` counts as a reached stayer and `before_unkeyed`
  as a stayer's view of the nominated namespace declared before the
  directive; either one rules out retargeting, so the old directive is
  kept, and paired when some reached unit moves. Neither makes the
  movers' view declared before the directive.

Decided from the reached keys alone, U3 is wrong in three shapes, each with
a `_dep` variant where a dependency declares `acme::in::rf` and the post
image compiles and calls it:
`namespace L = ::legacy::in;` reaching the keyless `rf` and a moving `P`
would be retargeted to `::acme::in`, and `L::rf(0)` would name nothing; so
would a file-scope `namespace GL = legacy::in;` used as `GL::rf(0)` and
`GL::P{}`; and so would `L` in `namespace L2 = L;` when `L2::rf(0)` is the
only use of `rf` and `L::P{}` is `L`'s own.

The extract fails closed (`unit_unknown`) when such a tie cannot be
recorded: argument-dependent lookup found the keyless unit through no
recorded associated class or enumeration in its namespace (or an enclosing
one; one in an inline namespace nested inside it, which
[basic.lookup.argdep]/2 also makes associated, is not counted: a known
over-refusal, fix round 12's SF-K3), or through a
closure type (or a qualifying namespace alias) that no declaration holds (a
lambda owned by a namespace's own text or by a parameter of no function);
a keyed partner
is written outside every opening (its text stays while its name would
move); a content-keyed partner in an owned file, or a reference in an
opening's own text, is at no member span.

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

#### Kind 32 — `destination` (`FACT_KIND_DESTINATION`, WP-193 fix round 2)

From WP-193's block `32..=39`. Records, for the blob's file, every declaration
this translation unit sees that names `rule.to` or one of its prefixes
(`09` §4 S5, the destination path; §5.3 `inline_mismatch`, the root form).
Read-only files are recorded too: a destination a dependency declares is the
case the checks are for. It also records (fix round 3) what the fold refuses
at the openings of `rule.from` in the blob's file when it is owned.

```
DestinationFact    := decls:    list<DestinationDecl>     strictly ascending by (depth, kind, offset, what)
                      openings: list<DestinationOpening>  strictly ascending by `offset`
                      (not both empty)
DestinationDecl    := depth:  uv     1..=to.len(): the prefix rule.to[..depth] the declaration names
                      kind:   uv     1 = namespace, 2 = inline_namespace, 3 = not_namespace,
                                     4 = ambiguous (fix round 4)
                      offset: uv     byte offset of the declaration's name (expansion location) in `file`
                      what:   str    non-empty, for a person: `namespace`, `class`, `typedef`, ...
DestinationOpening := offset:       uv  the opening's `open_offset` (the block's, §5)
                      close:        uv  the opening's `close_offset` (fix round 4), >= offset + 2
                      forbids_tail: u8  0 or 1
                      macro_depth:  uv  0 = none, else 1..=to.len()
                      (forbids_tail == 1 or macro_depth > 0)
```

- `close` (fix round 4, WD4): the fold keys an opening by it (§4.6), not by
  `offset`. An opening whose text reads differently in two observers (`INL
  namespace legacy {` with `INL` defined as `inline` in one) starts at a
  different `offset` in each (the declaration starts at `inline` in one, at
  `namespace` in the other), but its close brace is one token of the file that
  no macro before `namespace` moves: every reading shares it. The bound
  `close >= offset + 2` (the name and `{` lie between) makes a fix-round-3
  reader, which reads `close`'s first byte as `forbids_tail`, see a byte `>= 2`
  and reject the row as malformed rather than misread it: an older reader
  fails closed.
- `openings` (fix round 3): one entry per owned opening of `rule.from`
  (`path_with_anon == rule.from`) at which this translation unit sees either
  - `forbids_tail`: the tail `--to` writes there has more than one component
    and the opening cannot take one (it is `inline`, carries a written
    attribute, or (fix round 4, WD3) has any token between `namespace` (or
    `inline`) and its `{` other than the components of its name and `::`, or
    any macro expansion there; the WB3 rule of §9, now the fold's, §4.6 WC3);
    or
  - `macro_depth`: the least 1-based component of `rule.to`, among those the
    renamed opening spells (past a shared parent prefix of a multi-component
    `--from`), that is the name of an object-like macro (`#define` or `-D`)
    in effect at the opening's name token: defined before it in translation
    order and not ended before it by `#undef`, `-U`, a redefinition or
    `pop_macro` (`push_macro` interruptions are not modelled: a macro pushed
    and popped around the opening counts as in effect, conservatively). A
    function-like macro does not expand before `{` and is not one. The
    extractor requires the preprocessing record and fails without it.

- `namespace` / `inline_namespace`: an opening of the namespace whose path is
  the prefix, written as a member of the prefix's parent (`rule.to[..depth-1]`,
  inline and unnamed namespaces spelled); the kind is the inline-ness of the
  namespace's **first** declaration in this translation unit.
- `not_namespace`: anything else that the prefix's last component names as a
  member of the parent's scope as qualified lookup sees it (inline and unnamed
  namespaces transparent): a class or class template, a typedef or alias
  declaration, a variable, a function or function template, an enumeration, an
  unscoped enumerator of an enumeration in that scope, a concept, a
  using-declaration, a namespace alias; and a namespace of that name reached
  only through an inline or unnamed namespace (an opening in the parent would
  declare a second namespace of that name beside it, which lookup then finds
  ambiguous, not the destination). A block-scope function declaration or
  `extern` variable (in a function, member function or lambda body) enters its
  innermost enclosing namespace, as `rename`'s `name_taken` has it
  (`spec/edits.md` §9.5: "A block-scope `extern` declaration enters its
  innermost enclosing namespace"), and is recorded there, its `what` prefixed
  `block-scope` (fix round 3, WC2). A class member, a local class, an ordinary
  or `static` local variable, a block-scope using-declaration, a scoped
  enumerator, a member of another namespace, or a specialisation declares no
  name there and is not recorded.

- `ambiguous` (fix round 4, WD1): a declaration, of any kind (a namespace, a
  class, a function, a variable, a typedef, an alias, an enumerator, a
  concept, a using-declaration), named `rule.to[depth-1]` where the new
  namespace `rule.to[..depth]` would also be found once the rename declares
  it, or which it would hide. Recorded only when this translation unit does
  not already declare `rule.to[..depth]` (then the rename declares no new
  name), and when the declaration is
  - a member of `rule.to[..m]` for some `m < depth`, as qualified lookup there
    sees it (inline and unnamed namespaces transparent): through an inline
    parent the new name is found there together with it (`inline namespace
    outer { namespace acme` beside a global `acme`, where `acme::g()` becomes
    ambiguous), and from inside `rule.to[..depth-1]` the new name hides it
    (conservative: this refuses a global `acme` under a non-inline `outer` too,
    a case where a use of `acme::g()` inside `outer` would change meaning); or
  - anywhere a using-directive brings the new name: a directive (at file
    scope, or in a dependency, before or after the opening) nominating
    `rule.to[..depth-1]`, a namespace that holds it through inline namespaces
    only, or one that nominates such a namespace in turn.

  `what` names the declaration as for `not_namespace`. A scoped enumerator, a
  member of an unrelated namespace and a block-scope name that stays in its
  block are not recorded.

The fold (§4.6) reads every observer's rows; the map reads the folded root
extension 32 (§5.1).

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
  The same holds for a member of an **inline** root namespace, which clang
  prints unqualified (`f()` for `legacy::f`). The qualified name is
  `slip_model::migrate::policy_name(display, namespace_path)`, and the map
  displays subjects, and so pins, by it (WP-193 fix round 2, N-B1), so a
  rendered pin always names its entity as a `stay` entry. This holds for
  a `contested` site's pins too (§8.3, WP-193 fix round 4, OPEN-1): they are
  the subjects of the rejected `replace` or `insert`, every one a unit key
  (`ensure_subject` writes no other), so each parses back as a `stay` this
  resolution accepts, and staying them takes the claim away (SF-D1's round
  trip).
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
entity. A key no ownership entry names is not known to be a dependency, so
it is checked as owned; the extract gives every key a friend tie names an
entry (kind 1; a block-scope tie's ends are listed by the digest already), so a read-only one is exempt by its entry, never by a weaker
guard (WP-192 review C2).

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
observers (union of `members`, union of `barriers`, union of `unkeyed`,
whether some observer flags a skipped group without a `skipped_group`
barrier, and the set of distinct `(namespace_path, in_included_root)` views),
stayers, movers and **unread** skipped groups of nested openings in the same
file are counted by offset containment (`parent.body_lo <= child.open_offset &&
child.close_offset <= parent.body_hi`):

- **M1 (`AllMovers`)**: zero total stayers in this opening and its nested
  openings (`runs` is empty).
- **M2 (`AllStayers`)**: at least one total stayer, zero total movers, no
  unread skipped group in this opening or any nested opening, and not enclosed by a
  `Mixed` opening (`runs` is empty); and every opening of a root kept whole
  under "Empty pin sets" below.
- **M3 (`Mixed`)**: otherwise — including when every visible member is a stayer
  and the opening has an unread skipped group (`09` §5.2), or when a nested opening holding
  stayers sits inside a `Mixed` outer opening (so its stayers are wrapped at
  the innermost level up to the root).

A skipped group is **unread** (WP-193 fix round 4, OPEN-2) when no observer
parsed it: a `skipped_group` barrier whose span `[lo, hi)` contains no
member's or `unkeyed` entry's span of the merged opening, or an observer's
`has_skipped_group` with no such barrier (its span unknown). A group one
observer skips and another reads holds nothing a reading did not see, so it
does not make the block mixed (`09` §5.2's reason, a mover no observer
parsed, is absent); until fix round 4 every flagged group did, OR-ed over
the observers, and an all-stayer block read one way under `#ifdef` and
skipped the other was renamed half-way (the rename half of M3 on one
reading, contested by the other reading's `keep`, `pin none`). A group that
holds no declaration at all is unread in every reading and still counts.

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
  `AllStayers` and the unit keeps `legacy::…`. Its uses keep their meaning
  (WP-175 fix round 11, §2.2 "Ties to a unit with no key"): a qualified use
  whose qualifier finds the same namespace from anywhere needs no edit, and
  every unit holding an unqualified, argument-dependent or relatively
  qualified use is tied to it and stays with it, by tie, never by a
  respelling. When the root's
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

### 4.6 The destination (`to_not_namespace`, root extension 32; WP-193 fix round 2)

Over every observer's kind-32 rows (a row whose `depth` or `macro_depth`
exceeds `rule.to.len()` fails the fold with `FoldError::BadBlob`):

- **S5, the destination path (`09` §4 S5):** if any row is `not_namespace`, the
  fold fails before resolving the policy with `FoldError::ToNotNamespace`,
  naming the least such declaration by `(depth, file, offset, what)`:

  ```
  fold: to_not_namespace: `<prefix>` is a|an <what> at <file>@<offset>, not a namespace: no opening of the destination can be written
  ```

  It is an input error: no stay set cures it, and nothing is edited.
- **WC1, a `--to` component that is a macro (fix round 3, `to_is_macro`):** an
  opening whose block the fold does not keep whole (its disposition is not
  `all_stayers`) and at which some observer records `macro_depth > 0` fails
  the fold with `FoldError::ToIsMacro`, naming the least such opening by
  `(file, offset)` and its least component:

  ```
  fold: to_is_macro: `<component>` is an object-like macro defined at the opening at <file>@<offset>: the renamed opening would expand it
  ```

  It is an input error, like `to_not_namespace` and `rename`'s `name_taken`
  for a macro (`spec/edits.md` §9.5): the renamed opening would open the
  macro's expansion (`acme_v2`, or nothing). A block every unit of which stays
  is not rewritten and does not refuse.
- **WD1, `to_ambiguous` (fix round 4):** when some observer records an
  `ambiguous` row, every opening of `rule.from` whose disposition is not
  `all_stayers` gets the block refusal `to_ambiguous` (`BlockRefusalKind` 5,
  `Reason::ToAmbiguous = 28`) at `(open_offset, close_offset)`, pinning the
  movers of its subtree across every observer; every block of its root is
  marked refused. With no mover anywhere the empty-pin rule of §4.4 keeps the
  root whole. The fold output's `notes` name the least row by `(depth, file,
  offset, what)`: `to_ambiguous: a new `<prefix>` would be found together
  with, or hide, `<component>` (<what>) at <file>@<offset>: every opening of
  `<from>` that would be renamed refuses`. Unlike `to_not_namespace` it is a
  refusal, not an input error: staying the root's movers cures it (nothing is
  renamed, so nothing new is declared).
- **WC3, `nested_opening` (fix round 3):** an opening that some observer
  records `forbids_tail` at, and whose disposition is not `all_stayers`, gets
  the block refusal `nested_opening` (`BlockRefusalKind` 4) at
  `(open_offset, close_offset)` pinning the movers of its subtree across every
  observer, as `macro_body` does (§4.4); every block of its root is marked
  refused (no wrap). With no mover anywhere, the empty-pin rule of §4.4 keeps
  the root whole. Until fix round 3 each observer refused it with its local
  movers, so an observer with none voted `keep` at a site no `replace` was at,
  and the other observer's rename went through. From fix round 4 (WD4) the
  fold keys kind 32's openings by `close` (§2.2), so readings that start at
  different offsets are one opening: each of their blocks is refused with its
  movers, and a reading with no mover no longer leaves a `pin none` that a stay
  would cure.
- **The empty-pin invariant (fix round 4, WD4):** a `contested` or
  `nested_opening` refusal rendered `pin none` is allowed only when no stay
  set cures it. The tests check it over every case of
  `tests/transform/migrate` and of `relocate_refusals`: each such refusal is
  listed with the reason no stay cures it, and the run that stays every unit
  under `rule.from` must still refuse.
- Otherwise, for each depth some observer declares as a namespace, the fold
  records whether some observer sees it inline and whether some observer sees it
  non-inline, as root extension row **32** (`BASIS_EXT_DESTINATION`), written
  before any pluggable rule's root rows (a rule that also emits kind 32 is a
  duplicate) and omitted when no observer declares any prefix:

```
DestinationExtension := prefixes: list<DestinationPrefix>   non-empty; strictly ascending by `depth`
DestinationPrefix    := depth: uv                            >= 1
                        flags: u8                            bit 0: some observer sees it inline,
                                                             bit 1: some observer sees it non-inline;
                                                             1, 2 or 3 (0 and > 3 are malformed)
```

The map reads it once per translation unit, at the first root opening that
needs rename (§9), recording the root-extension lookup in section 41.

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
BlockRefusalKind := include_split = 1 | macro_body = 2 | unkeyed_unit = 3 | nested_opening = 4
                  | to_ambiguous = 5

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
(`pin none`, `09` §11.3, meaning incurable). From WP-193 fix round 4
(OPEN-1), so does every `contested` site refusal that reduce records for a
`replace` or `insert` written by namespace-migration shards (§8.3). Neither shard section 32 (`edits`)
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
PinEntry := site:    PinSite
            pins:    list<KeyId>   strictly ascending (empty = `pin none`, incurable)
            reasons: list<Reason>  strictly ascending, never `none` or `outcome_only`;
                                   non-empty, except at a `contested` site (EDTS 3), where empty
PinSite  := tag = 0, place: Place           range site (edits.claims / set.refusals)
          | tag = 1, site:  InsertSite      insertion site (insertions.claims / insertions.refusals)
```

`reasons` (WP-193 fix round 2, N-B2) is every reason a `refuse` claim at the
site was given, by any claim of the shard (section 46) or of any refusing
observer (EDTS 3): a site refused for two reasons says both, where the claim's
own `reason` keeps only the least (`spec/edits.md` §4.3). `Reason` is the enum
of `spec/edits.md` §4.2, encoded as its `uv` code. A `contested` site's
refusal is no `refuse` claim and has no reason (its cause, `contested`, is
the set's, `spec/edits.md` §6), so its entry's `reasons` is empty
(EDTS 3 only; section 46 holds no contested site). (Sections 46 and EDTS 3 are
WP-193's and had no reader before this field.)

Ordering on `PinSite`: `Range(file, lo, hi)` sorts before `Insert(file, at, side, rank)`;
within each variant, lexicographically by all fields.

In JSON (`sections.pins`):

```json
[
  {
    "site": { "range": { "file": 0, "lo": 16, "hi": 24 } },
    "pins": ["<64-hex-key>"],
    "reasons": ["include_split", "inline_mismatch"]
  },
  {
    "site": { "insert": { "file": 0, "at": 42, "side": "before", "rank": 0 } },
    "pins": [],
    "reasons": ["operator_unknown"]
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
| 8a | each `entry.reasons` is non-empty | entry's first byte | `sections.pins[i]` |
| 8b | each `entry.reasons` strictly ascending | offending reason | `sections.pins[i].reasons[j]` |
| 8c | no `entry.reasons` element is `none` or `outcome_only` | offending reason | `sections.pins[i].reasons[j]` |
| 8d | every `Refuse` claim's `reason` is in its site's `entry.reasons` | entry's first byte | `sections.pins[i]` |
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
| 5a | each `entry.reasons` is strictly ascending and holds no `none` or `outcome_only`; it is empty when the site's refusal in `set.refusals` or `insertions.refusals` has cause `contested`, non-empty otherwise (WP-193 fix round 4) | entry's first byte, else offending reason | `sections.pins[i]`, else `sections.pins[i].reasons[j]` |
| 6 | every `entry.site` names a site refusal in `set.refusals` (`file` present) or `insertions.refusals` | `site` tag byte | `sections.pins[i].site` |

### 8.3 Join in reduce

When `slip_reduce::reduce` reads map shards carrying section 46 (`pins`), it
attaches each shard's pin set for a `Refuse` claim to that claim's site key
(in both range and insertion streams). Joining `Refuse` claims over observers
combines their pin sets per site as a commutative, associative join:

- An empty pin set (`Some([])`, `pin none`) means **incurable** and **absorbs**
  in the join: `Some([]) ⊕ Some(x) = Some([])` and `Some(x) ⊕ Some([]) = Some([])`.
  Block-level and block-name refusals never emit an empty pin set (when an
  observer sees no local movers at an uneditable block name, or at an opening
  refused `inline_mismatch`, it writes `keep`, §9); empty
  pin sets are reserved for genuinely incurable refusals (such as
  `operator_unknown`, or R5). (`nested_opening` wrote `pin none` until WP-193
  fix round 2, WB3; from fix round 3 it is the fold's, with the block's movers
  across every observer, §4.6.)
- Two non-empty pin sets union: `Some(a) ⊕ Some(b) = Some(a ∪ b)`.
- The reasons of a site always union, whatever the pin sets (WP-193 fix round
  2, N-B2): the run report renders one line per reason at the site, each with
  the site's joined pin set.
- `Some([])` (`pin none`) remains distinct from `None` (absent pin set, e.g.
  from a non-migration shard): `Some(x) ⊕ None = Some(x)`, `None ⊕ None = None`.
  While `09` §11.2's text output renders both absent and empty pin sets as
  `pin none`, `--format json` and `EDTS` JSON (`sections.pins`) keep the two
  distinct (an absent pin set omits the entry/section; an empty pin set writes
  `"pins": []`).
- A refusal dropped because its subject was unselected is not emitted into
  EDTS 3. When no surviving refusal carries a pin set, EDTS 3 is omitted.
- **Contested sites** (WP-193 fix round 4, OPEN-1). A site where a `replace`
  (or an `insert`) meets a `keep` (or a `forbid`) is refused `contested`
  (`spec/edits.md` §5). When **every** shard that wrote the rejected claim
  carries a **pin vocabulary**, section 41 (`consulted`, so a namespace
  migration's), the refusal's pin set is the claim's joined subjects: the
  union, over every observer, of the subjects of the replaces that conflict
  at that site, all of them unit keys a `stay` names (§4.2). Staying them
  takes the replace away in the next round, and the site is kept. A
  rejected claim with no subject pins nothing (`pin none`: no `stay` takes
  it away; for example a block whose only declaration in the renaming
  reading is a `using enum`, which is no unit). Without a vocabulary in
  every such shard (any other transform, or a mix), the site has no pin
  set and no entry, so such edit sets keep their exact bytes and content
  ids. The entry's `reasons` is empty (§8.1). The flag is scratch state of
  the reduce (the run files' `ClaimVal`), never part of a shard or EDTS
  payload.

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
  `edits.subjects`). If every block-level refusal of the opening has an empty
  pin set, the basis is broken (§4.4: a refusal pins something) and the map
  fails (WP-193 fix round 2, SF-B3).
- **Multi-component `--to` openings (`Reason::NestedOpening = 25`, WB3, WC3)**:
  when the replaced tail has more than one component (`--to acme::v2`),
  `inline` openings and openings carrying written attributes (`[[...]]`, empty
  `[[]]`, GNU `__attribute__`; excluding out-of-header `#pragma` attributes)
  cannot be renamed. Until fix round 4 the text said macro-expanded attributes
  were seen too; they were only when sema kept the attribute, and one it
  drops (`[[]]`, an unknown or ignored attribute, or one a macro expands to in
  one observer only) was missed (WD3). From fix round 4 any macro expansion,
  `_Pragma`, or any other token between `namespace` (or `inline`) and the
  opening's `{` that is not a component of its name or `::` forbids the tail,
  without reading the expansion: conservative. A comment is not a token and
  does not. Measured on 60 macro-spelled openings of 20 LLVM 19.1.7 and libc++
  headers (`LLVM_LIBRARY_VISIBILITY`, `_LIBCPP_BEGIN_NAMESPACE_STD`, ...):
  the fix-round-3 rule refuses 40, this one refuses the same 40, so 0 extra
  refusals.
  From fix round 3 the fold refuses them (`nested_opening`, §4.6, from kind
  32's `openings`) with the block's movers across every observer, and the
  map writes that refusal by the basis rule above; an opening this observer
  sees as one that the basis does not refuse `nested_opening` at is a broken
  basis, and the map fails. Valid multi-component replacements are built as
  structured pieces (`Piece::Identifier` interleaved with
  `Piece::Literal("::")`), never string-joined code.
- **Refusals with the block's movers as the pin set** (WP-193 fix round 2): the
  refusals of the opening's own header pin the movers of the opening's subtree
  that this observer sees, as `macro_body` does (staying them leaves the
  opening with nothing to edit); with no local mover the observer votes `keep`
  at the opening's name token (tier 0) or its owned macro body token (tier 2)
  instead, the site another observer's `replace` is at, so reduce contests the
  two (fix round 3, WC3; until then the keep was at the anchor, where nothing
  contested it).
  - **`inline_mismatch` at the root (`Reason::InlineMismatch = 27`, WB1,
    SF-C1)**: the renamed opening writes the components of `rule.to` past the
    parent of `rule.from`; the last is inline iff the opening is written
    `inline` and the tail has one component, the others never are. The root's
    inline-ness is read from every declaration of it in this translation unit
    (fix round 3, SF-C1): it is inline iff one of them is written `inline`
    (the keyword at the opening's start or before its name, in the file or a
    macro body), read-only, kept and dependency declarations included.
    - When root extension 32 (§4.6) records some observer seeing one of those
      prefixes with the other inline-ness than the root's, in either direction
      and in any file (a read-only dependency included), the opening is refused
      `inline_mismatch`.
    - When the tail has one component, the root is inline and the opening is
      not written `inline` (SF-C1), the opening is refused `inline_mismatch`:
      renaming it would move its members out of an inline namespace. The map
      does not render the opening inline instead.
    - The inverse (fix round 4, WD2): when the tail has one component, the
      opening is written `inline`, and some other declaration of the root in
      this translation unit is not (an owned reopening, or one in a
      dependency), the opening is refused `inline_mismatch` with its movers as
      the pins. That other declaration stays (SF-C1 refuses it, or it is
      read-only), and renaming the opening that supplies the root's
      inline-ness would leave it the first declaration, non-inline: its
      members leave the inline namespace, or a later `inline` reopening stops
      compiling. Both routes reach a fixed point that compiles: with a `stay`
      of the other opening's member, this opening's movers are pinned; with
      none (deviation 4), both openings are refused and both stay.
  Every refusal that applies is written at the anchor (a site refused for two
  reasons carries both in its pin entry, §8.1).
  - **`to_ambiguous` (fix round 4, WD1)** is the fold's (§4.6), from kind 32's
    `ambiguous` rows (§2.2), beside the mirror case of `not_namespace` (a
    destination reached only through an inline namespace): the map writes it
    by the basis rule above, as `nested_opening`.
- **Pins name what `stay` resolves (fix round 4, SF-D1):** every rendered pin
  parses back as a `stay` entry the policy resolver accepts. The movers the
  map pins (`collect_block_movers`) are the units the ownership extract
  records under their `policy_name`: an owned namespace-scope unit that no
  digest names (a namespace alias, a using-declaration, a C-linkage function)
  is recorded too, so `stay legacy::L` names the alias `L`. Only owned units
  are recorded (a read-only one would add an S1 stay). A using-directive, a
  `static_assert`, an access specifier and an empty declaration are not
  units, and `using enum` has no unit key: none is ever pinned.
- **No CLI caller before WP-194 (N-D2):** `plan_unit` must not get a CLI
  caller until WP-194's wraps land. Today a `Mixed` block is renamed whole
  (the rename half of M3), which moves a closure holder WP-175 ties to a
  stayer (`d6-closure-holder`: the image does not compile).
- **Basis refusals this package does not plan (`unplanned_refusal`, SF-B2)**:
  dropping a refusal would move what it protects (a user's `stay` among them).
  So the map fails closed, with the error
  `unplanned_refusal: <path>:<line>:<column>: refuse(<kind>) with <n> pin(s) is a basis refusal WP-193 does not plan (...)`,
  when (a) a root opening it renames (a `replace` at its name token, tier 0
  or an owned macro body's tier 2) has a member-level refusal in its decision
  (`lo != open_offset`: an `#include` at member level that declares a stayer
  and a mover, `macro_body` of a member); (b) a nested opening inside a root it
  renames has a member-level refusal in its own decision; or (c) a block whose
  disposition needs no rename (`AllStayers`) carries a refusal. A refusal at a
  nested opening's own offset (its views disagree: a header read nested under
  two paths) is planned instead, at the nested opening's anchor with its basis
  pins, the claim an observer reading the opening as a root writes too. Inside
  a root that is refused or kept, nothing moves in the round and nothing is
  checked. M4-M1b (WP-194) consumes (a) and (b) when it writes wraps.
- **M1 (`BlockDisposition::AllMovers`)**: emits `replace` at the root opening's
  name token (`ext.name`) with structured name pieces and `subjects` equal to
  the sorted mover keys in the opening's subtree (never naming any stayer).
  A subject displays by the name a `stay` entry names it by (`policy_name`:
  the display, qualified by the namespace path recorded in the ownership fact
  when it carries no `::` before its parameters, as a member of an inline root
  does), so every rendered pin can be pasted into the policy (WP-193 fix round
  2, N-B1); the fold resolves policy entries by the same name.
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
| `m4.m1a.kept` | `keep` votes emitted (tier-0 M2 `AllStayers`, empty-mover unrecorded openings, empty-local-mover uneditable block names, and empty-local-mover openings refused `inline_mismatch` here, voted at the name token or owned macro body token) |
| `m4.m1a.macro_votes` | Tier-2 `replace` or `keep` votes emitted at owned macro-body tokens |
| `m4.m1a.refused` | `refuse` claims emitted by `plan_blocks` (basis block refusals at root and nested openings, unrecorded `include_split`, `nested_opening`, `inline_mismatch`, and read-only/crossing block-name refusals) |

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
  evaluate one written reference into `Decision::{Component, Keep { vote,
  macro_keeps }, Replace(Replacement), Refuse(Refusal)}`. There is no silent
  outcome (WP-195 FR2, ruling 0): `Component` is only a pure namespace or
  namespace-alias qualifier component, decided with the reference it
  qualifies; every other row and dependent name ends in an evaluated keep
  with its vote, a replace, or a refusal whose pins cure it (`pin none` only
  where the reason names the action that cures it). `plan_requalify` checks
  that every row was decided and counts any that was not in
  `m4.r1a.defaults_reached` (`defaults_reached_total()` in tests; always 0).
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
  `Injected` / `Builtin` and stayer referents still emit a `keep` vote when
  their spelled bytes live in an owned clean file (e.g. a tier-2 owned macro
  body expanded in a read-only file or a per-inclusion read-only reading of an
  owned header; WP-195 FR1, WA1/WA2), and are skipped otherwise; a moving
  referent emits `refuse(not_owned)` anchored per `09` §11.2 with pin set `{E}`.
- **R2(0) (`09` §6.2 R2(0))**: A name found in a local scope
  (`FoundScope::Local(_)` — block, parameters, class or base, template
  parameters, lambda, enumeration, designator, label) is kept immediately with
  **no capture test and no side test**. Conversion-function member names
  (`DeclKind::CXXConversion`, e.g. `operator Mine`) omit the outer span keep
  vote because their nested type token votes independently (WP-195 FR1, SF7).
- **R2(d) (`09` §6.2 R2(d))**: `Lookup::Member`, `Lookup::Injected`, and
  `Lookup::Builtin` are kept without qualification.
- **ADL (WP-195 FR2, ruling 9; interim until M4-R2's R6a)**: `Lookup::Adl`
  (and `Lookup::Both` once ordinary lookup no longer finds `E`) is judged from
  Kiln's associated set for the row (`adl_set`, per specialisation
  `spec_adl_set`), never re-derived. ADL post-image *reaches* `E` when an
  associated class or enumeration, or an associated namespace not under
  `from`, has `home(E)`'s post-image path. The call keeps iff it reaches `E`
  and gains nothing; it refuses `unsupported_role`, pinning the movers, when:
  - it no longer reaches `E` (pins: the moving associated entities in `E`'s
    pre-image namespace, and `E` if it moves);
  - a moving associated class or enumeration lands in a namespace under `to`
    that already exists in the unit and declares `E`'s name, or the name is
    captured (a dependency's declaration joins ADL's set; whether it is viable
    is overload resolution's to say, and Slip runs none: `planted-swap-template`);
    pins: those movers and `E`;
  - the context moves and ordinary lookup of the name from its post-image
    context reaches a namespace under `to` that already declares the name, or
    the name is captured (R6a (ii): a non-function there turns ADL off;
    `adl-hidden-friend-refused`); pins: the context's unit. Operators and
    ud-suffixes are tested against the TU's declared-names index under the
    key `operator` + token (`operator"` for any literal operator), since a
    dependency's operator declared under `to` joins the candidates; an
    unqualified operator or ud-suffix whose context moves and whose resolved
    callee would face such a declaration refuses pinning the context's unit
    and the callee's movers (`fr2_operator_lookup_gains_refused_with_curing_pins`);
  - the set holds a namespace under `from` that no associated class explains
    (unknown; and an operator's set that misses `E`, K1/K3): refused iff `E` or
    the context moves, pinning them.
  `Lookup::Both` that fails R2(b)/R2(c)/using-shadow and is not kept by ADL
  refuses `unsupported_role` pinning the moving side among `{E, ctx(p)}`
  (`pin none` when captured).
- **First-identifier capture test (`09` §6.2 R2, R5)**: For non-local ordinary
  lookups, the first written identifier is checked against `CaptureSource`:
  - `MergeOnly` exempts a namespace qualifier component (`sub::x`), never a
    non-namespace entity (`Cls::k`, unqualified `f`).
  - A leading `::` bypasses first-identifier capture.
- **R2(a) (`09` §6.2 R2(a))**: A qualified name is kept iff its first
  identifier is not captured and every namespace / namespace-alias component of
  its qualifier resolves post-image to `home(E)`'s path (honouring written
  inline namespaces, U1 directives on the first component, and U3 aliases).
  Untouched directives, namespace aliases, and using-declarations whose target
  is written relative to (or inside) a moving block/context — or traverses an
  unreliable alias or directive — are treated as unknown (WP-195 FR1, WA3/SF6),
  forcing R3/R4 to respell from the root (or refuse if uneditable). Namespace
  aliases and using-declarations are units (`entity_info` determines their
  post-image enclosing namespace even inside mixed blocks).
- **R2(b) (`09` §6.2 R2(b))**: An unqualified name found in an enclosing
  namespace (ignoring compiler-synthesised implicit `UsingDirective`s for
  unnamed/inline namespaces) is kept iff its first identifier is not captured
  and either neither `E` nor `ctx(p)` is affected by the move (`!ent.under_from
  && !cinfo.moves`) or `home(E)`'s post-image namespace encloses `ctx(p)`'s
  post-image namespace.
- **R2(c) (`09` §6.2 R2(c))**: An unqualified name found through a written
  using-directive `U` is kept iff its first identifier is not captured and
  `home(E)` is nominated post-image by `U` (or U1's retargeted/paired
  directive, failing closed on untouched relative directives in moving contexts
  per WA3) from a scope that still applies.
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
- **Using-declarations (WP-195 FR2, ruling 1)**: a `Role::UsingDecl` row is a
  qualified name whose context is the using-declaration's unit; it follows
  R2(a)/R3 (respelled to the namespace it named when its qualifier would now
  reach another, b12), and refuses `unsupported_role` pinning the moving
  targets when its targets no longer share one post-image scope or that scope
  is a namespace something else already declares (the snapshot would gain).
  A qualified name found through a namespace-scope using-declaration is
  compared with the using-declaration's scope (WB7); a `UsingDecl` row with
  no recorded shadow whose qualifier names another namespace is compared with
  that namespace.
- **Using-directives and namespace aliases (ruling 1)**: the target row keeps
  when its post-image resolution is exactly its pre-image target, or nothing
  it involves is under `from`. Otherwise an alias, and an untouched directive
  or alias whose target is reliable, refuses `unsupported_role` pinning the
  context's (or the alias's) movers; when neither moves, it pins what its
  target was found through and that moves (recursively): a moving alias, or
  the moving units of the block holding a moving using-directive, which
  goes where its block goes (`c16`; never `pin none` when a stay cures it). A directive that now also reaches a
  namespace a dependency declares refuses only if a declared name there is
  spelled by an unqualified name of the unit that does not denote a
  declaration of the directive's own target (b15; names found in the target
  are judged by their rows, `wa3-relative-directive-silent-rebind`).
- **Operators and ud-suffixes (ruling 3)**: `Role::Operator` and
  `Role::UdSuffix` rows are evaluated like calls from Kiln's `how` and
  associated set: local, `Builtin` and `Injected` keep with no vote; `Member`
  keeps for the member-only operators (`=`, `[]`, `()`, `->`, conversions) and
  is otherwise an unknown set; `Adl` follows the ADL rule; ordinary lookups
  follow R2. They have no qualified spelling, so one that needs an edit
  refuses `unsupported_role` with the pins that cure it. Capture (R5) is a
  property of identifiers and is not consulted for them.
- **Untouched code (ruling 5)**: a qualified name whose entity, scope and
  context are not under `from` and none of whose qualifier components is
  (or is an alias) keeps without a test unless its first identifier is
  captured (R5): an arrival on its unchanged chain (R11, `c21`) or a new
  directive changes what it finds, so it is then respelled by its referent
  (R3) or, dependent, refused. Capture is per file, so code beside a moving
  context is over-qualified there (`c19`), never under-qualified; otherwise
  code outside the migrating set is never respelled.
- **Reliability (ruling 6)**: an untouched directive or alias is reliable
  only if the directives and aliases its target was found through still apply
  from the post-image placement, recursively (`directive_scope_applies` on
  the post-image placement).
- **R12 before R3/R4 (ruling 4)**: the macro tier of the whole name is
  classified before any spelling is built; a name that needs an edit and has
  no plain bytes (pasted, crossing, read-only macro body) refuses with its
  reason and pins. Slip never reads bytes to find the name. A declarator-id
  (`Role::Redecl`) of a moving entity whose bytes Kiln gives no editable range
  for (a declarator in a non-main file reached through `#include` of a `.inc`
  or header: Kiln returns none, `c01`, `c08`) refuses `crossing` pinning the
  entity, never a silent skip (`fr2_declarator_outside_main_file_refused_crossing`).
- **R8 & R12 (`09` §6.2 R8, R12, §9.1–§9.2)**: Every edit covers the whole
  written name (`[whole_lo, name.hi)`, including leading `::` and all namespace
  qualifier tokens) as one `Piece::Spelled { key, text }` where `key` is the
  referent's pre-image `KeyId` (`Keys::key_id(written::origin(unit, referent))`,
  verified by `slip_digest::spelling::check_spellings`). A `replace` claim's
  `subjects` lists ONLY the moving units whose staying removes the need for the
  edit (never a read-only or staying referent; WP-195 FR1 Addendum N-E2), so
  `slip_reduce`'s `contested` pin promotion (§8.3, OPEN-1) always produces a
  curable pin set (or `pin none`). A multi-token name whose tokens cross tiers
  or macro boundaries is `refuse(crossing)` only when it needs an edit (silent
  when R2 keeps it; tested after R1 and before R8). Tier 0, tier 1 (excluding
  stringised / paste-operand parameters, which refuse `pasted` per `09` §9.1),
  and owned tier 2 macro-body references are editable; read-only tier 2
  (`macro_body`), tier 3 (`pasted`), and tier X (`crossing`, `not_a_file`,
  `directive`, `rebuilt`, `file_recoded`) refuse with §11.3 pins.
- **R9 interim (`09` §6.2 R9, `Reason::Dependent = 40`) & unresolved entries
  (SF3)**: Entries flagged `REF_UNRESOLVED`, and entity-less entries lacking
  `REF_DEPENDENT` (not `REF_BUILTIN`), refuse with `Reason::NotPlain` and
  `pin none` in owned files (never silently dropped). A dependent name with no
  definition-context found set (a name a dependent base's using-declaration
  introduces, or a member named in a dependent scope) keeps if member-like
  (after `.`/`->`, or qualified by a non-namespace), or, under ruling 5, when
  its context does not move and no qualifier component touches `from`;
  otherwise it refuses `dependent` pinning the moving context (curing: stay
  the context; Kiln request: a found set for such names). A found set whose members all pass R2 (or, untouched, touch
  nothing under `from`) keeps. An unqualified call whose set carries
  `FOUND_ADL` is also judged at each specialisation Kiln records
  (`specs_of`, `spec_adl_set`) by the ADL rule above, for callees not in the
  definition-context set (WB4, ruling 2); with an empty definition-context set
  and a moving context it refuses, pinning the context, when ordinary lookup
  from the post-image context could gain a declaration of the name (captured,
  or declared in an existing namespace under `to` on that context's path:
  b20). A member that ordinary lookup at the definition no longer finds needs
  an edit even where ADL at the specialisations seen finds it (`09` §6.2 R9
  `dependent_adl`: not every instantiation is seen). Otherwise, in a read-only file it emits
  `refuse(not_owned)` (R1, pinning the moving members of the found set); in an
  owned file it emits `refuse(dependent)` (`Reason::Dependent = 40`) pinning
  the moving members of the found set plus `ctx(p)`'s unit if `ctx(p)` moves
  (or the moving members of the found set alone when qualified, and
  `ctx(p)`'s unit when none of them moves; **`pin none`**
  when captured under R5 per `09` §11.3, WP-195 FR1 SF4). A qualified member
  found through a namespace-scope using-declaration is compared with that
  declaration's scope (WB7, c23, c25). A found declaration reached through a
  qualifier naming another namespace with no shadow recorded refuses
  (`kiln/missing-shadow`, WP-195 fix round 3): Kiln records it since WP-3719.
- **Macro-body name keeps (ruling 7)**: a kept name whose qualifier is in a
  macro argument and whose name token is in the macro body (a crossing whole
  name) votes `keep` on the body's name token, so another expansion's edit of
  that token contests rather than silently changing this one.
- **Accepting keeps (ruling 8, `spec/edits.md` §4.3)**: a keep whose referent
  moves (or whose using-shadow scope does) records the spelling it would accept
  (`KeepSite.accepts`: the R3/R4 spelling of `E` built in its own reading); when
  every keep at a site accepts exactly the one replace's pieces, the site is
  live, not contested.
- **`keep` votes (`09` §3.4, `spec/edits.md` §4.3; WP-195 FR1 WA1/WA2)**:
  **Every** kept reference casts a `keep` vote on its owned bytes, whatever its
  interest — across R2(0), R2(a)–(d), R1 owned-byte skips (tier-2 owned macro
  bodies expanded in read-only files and per-inclusion read-only readings of
  owned headers), macro tiers 1 and 2, multi-configuration headers, and kept
  dependent names. Kept qualified references whose qualifier components lie in
  an owned macro body also emit tier-2 `keep` votes on those components so
  conflicting macro-body edits contest cleanly.

### 10.3 Counters (`m4.r1a.*`)

| Counter | Definition |
|---|---|
| `m4.r1a.references_examined` | Resolved written references examined by `plan_requalify` (every row but pure namespace qualifier components) |
| `m4.r1a.keeps_written` | `keep` vote claims written by `plan_requalify` (primary whole-name votes plus tier-2 macro-body qualifier keep votes) |
| `m4.r1a.edits_written` | `replace` claims (`Piece::Spelled`) written by `plan_requalify` |
| `m4.r1a.refusals_written` | `refuse` claims written by `plan_requalify` (`not_owned`, `crossing`, `macro_body`, `pasted`, `dependent`, etc.) |
| `m4.r1a.dependents_examined` | Dependent written names examined by `plan_requalify` |
| `m4.r1a.defaults_reached` | Rows that no rule decided (ruling 0); always 0, asserted by the tests |

## Tests

- `crates/slip_model/tests/migrate.rs` — reader guards and round trips for
  `FactBlob`, all five built-in fact kinds, unknown future fact kinds, shard
  sections 40 (`facts`) and 41 (`consulted`), `BasisRoot` (`BASI`), all four
  basis parts, `Policy::parse`, `BasisLookup`, and unlisted section ids `35..=39`.
- `crates/slip_model/tests/pins.rs` — binary/JSON round trips, byte
  preservation when absent, and a reader-guard row for every field of shard
  section 46 (`pins`) and edit-set section EDTS 3 (`pins`), including subject
  membership and missing-section-46 enforcement when section 41 is present.
- `crates/slip_reduce/tests/fold.rs` — fold engine unit tests, fixed-point S7
  chains, pluggable `FoldRule` extensibility, `basis_stale` checks,
  consulted-entry negative-lookup remapping, and the 2,400-shard / 3,000-blob
  cost-guide benchmark plus lazy per-file part loading verification.
- `crates/slip_reduce/tests/pins.rs` — multi-observer pin-set join in
  `reduce`, absorbing `pin none` in both observer orders, absent vs empty
  distinction, unselected-subject refusal/pin dropping, and EDTS 3 omission.
- `crates/slip_refactor/tests/relocate_fold.rs` — end-to-end multi-observer C++
  parsing, raw fact extraction, blob deduplication (`facts-blob-written-once`)
  and fold tests covering every named test of WP-175.
- `crates/slip_refactor/tests/relocate_blocks.rs` — M4-M1a block disposition
  and rename tests, W1–W4 and SF2 probes plus adversarial variants, owned vs
  read-only macro body votes/refusals, crossing refusals, two-observer identical
  claims, consulted negative-lookup remapping, and the in-process migration case
  driver (`tests/common/migrate_driver.rs`).
- `crates/slip_refactor/tests/requalify.rs` — M4-R1a requalification rule
  engine tests: all 30 `M4-R1a` + 9 `M4-M1a` `INDEX.md` cases (including
  `clang++-19` post-image compile checks and `slip_digest::spelling::
  check_spellings` trusted-base verification on both INDEX and inline cases),
  `engine_every_lookup_consulted`, adversarial variant probes `V1`–`V12`,
  Fix Round 1 regression & variant suites (`fr1_wa1_wa2_every_keep_casts_a_vote`,
  `fr1_wa3_sf6_relative_targets_and_m14`, `fr1_sf4_and_ne2_pins_must_cure`,
  `fr1_sf2_sf3_m19_and_sf7`), Fix Round 2's `fr2_*` suites (the reviewer's
  round-2 probes `FR2_PROBES` with compile-and-run of each post-image, the
  curing pin sets, ruling 0's no-default check and the ADL-gain fixtures), and
  the non-flaky distinct-reference cost, memory,
  and vote-volume benchmark (`cost_guide_real_distinct_refs_and_memory_and_votes`).

## Open questions

- When WP-150 stage 3's ownership join lands on `main`, `ownership` folding in
  `slip_reduce::fold` can consume the shared join helper directly without
  changing `FactBlob` or shard section 40.
- S4 (ADL preservation) and S5 (destination collision detection) will plug into
  `FoldRule` and add fact kinds `>= 6` in later M4 packages without altering
  the formats specified here.
