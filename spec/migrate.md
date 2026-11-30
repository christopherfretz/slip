# Namespace migration: raw facts, fact blobs, the fold engine and the basis

> Status: draft. Introduced by work package WP-175 (M4-F2); survey raw facts,
> report and `slip migrate survey` added by WP-192 (M4-S0).
> Design rationale: `docs/design/09-namespace-migration.md` §3.1–§3.5, §4, §5.1–§5.2, §9.4, §11.1 and §14.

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
  unit with its user; the alias's target is decided by reach, below), with,
  from each such component, every alias under `from` on its alias-of-alias
  chain (`namespace L2 = L;` and `L2::rf`: `L2` and `L`; WP-192 WA4), and
  every re-declaration of each of these aliases (`namespace L = in;`
  written twice, in one file or in two: both; WP-192 fix round 2, WB2). Kiln
  links no namespace-alias re-declarations (`kiln/spec/ast.md` §4.2), so
  Slip groups them by declaring scope (through linkage and `export`
  blocks), name and target, as a valid program requires; at block scope it
  groups by the enclosing function, which can only add ties (a ledgered
  workaround, `docs/requests/kiln-workarounds.md`). An alias written only as
  a using-directive's nominated name is not tied here: the directive is,
  below. The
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
in a use's qualifier, their alias-of-alias chains and their
re-declarations; the fields are WP-192's):

- the `aliases` fact (kind 24) **must** carry `reached_unkeyed` per alias:
  set when any unit reached through the alias has no unit key, a use held
  by an opening's text or by no unit included. Reach is credited to
  **every alias on the chain** (WA4): a use through `L2`, where
  `namespace L2 = L;`, reaches through `L2` and through `L`, and a
  directive whose nominated name is written through an alias credits its
  reached units, keyed or not, to that alias's chain. Reach credited to an
  alias is credited to **every re-declaration** of it (WB2: a use resolves to
  one declaration, the one Kiln's lookup chose, and Kiln links none to
  another; grouped as for WK2 above), so `namespace GL = legacy::in;` written twice gives two
  rows with the same `reached`. This holds for every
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
Emits one row per function template (skipping implicit and explicit
instantiations; MF1). A dependent parameter type contributes nothing to
`assoc_entities` or `assoc_namespaces` and does not set `assoc_unknown`;
`assoc_unknown` is set only by K6 `Unknown` kinds (U1–U7).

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
associated sets (`09` §3.3, §4 S4(b), §11.1 operator bridges). For operator uses,
the associated set is computed from the expression's **operand types** per use
(`09` §6.2 R6b; WA1), memoised by the operand-type tuple, walking only rows whose
callee or associated set touches `from`; a K6 `Unknown` entry sets
`assoc_unknown = 1`.

A use in a template is recorded per specialisation (WB1, WP-192 fix round 2):
each specialisation's row carries the associated set of that
specialisation's own expression, found by matching Kiln's
per-specialisation row and the walked operator expression on the
specialisation, never on the token alone. The walked set **must** equal
Kiln's set for the row; when no matched expression's set does, the row is
`assoc_unknown` (a debug build asserts). So two instantiations whose
operands differ give two rows, and two with the same set give one. One token
that is several expressions of one specialisation (a pack expansion) is
walked once; the rows of its other expressions are `assoc_unknown`. A
per-specialisation row for which Kiln recorded no set (a named ADL call or
an operator) is `assoc_unknown`, never a known empty set (N-B2). A
per-specialisation operator row for which the walk has no expression at all
is `assoc_unknown` too, and never takes Kiln's set in the walk's place
(WP-192 re-check c, N-c1). Valid code reaches it: an operator in a `decltype`
of an alias template's specialisation (libstdc++'s
`std::__optional_eq_t<T, U>`, `decltype(declval<const T&>() ==
declval<const U&>())`), whose expression `operator_exprs` does not walk; so a
debug build does not assert there (it asserts only when matched expressions
all have Known sets different from Kiln's).

No row is written for `operator new`, `operator new[]`, `operator delete` or
`operator delete[]`, in any form (placement, sized, aligned, a class's own,
written as a call or chosen by a new- or delete-expression): their lookup is
never argument-dependent, only the class's scope and then the global scope
([expr.new], [expr.delete]), and an allocation or deallocation function can be
declared nowhere else ([basic.stc.dynamic.allocation],
[basic.stc.dynamic.deallocation]). The test is Kiln's declaration name of the
callee (WP-192 re-check c, N-c6).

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
one list is non-empty. `is_defined` is true for both function definitions and
variable definitions (non-`extern` or initialised; SF1).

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
§3.3, §7 U1). A directive written inside `extern "C"`, `extern "C++"`, or
`export` belongs to its enclosing namespace or block scope (walking
transparently through `LinkageSpec` and `Export` declarations; WA2).
`before_sample` and `before_unkeyed` scan direct members of the nominated
namespace declared before the directive (excluding nested namespaces,
conservative under R5; N3). `reached_unkeyed` and `before_unkeyed` are set by
reach as specified in §2.2 ("Aliases and directives that reach a keyless unit";
WA3).

```
DirectivesFact := entries: list<DirectiveEntry>  non-empty; strictly ascending by (file_offset, unit_pos)
DirectiveEntry := file_offset: uv, unit_pos: uv, scope: DirectiveScope,
                  nominated: list<bytes>, reached: list<digest>,
                  reached_unkeyed: bool,
                  before_sample: list<digest> (<= 8), has_more_before: bool,
                  before_unkeyed: bool
DirectiveScope := namespace(list<bytes>) = 1 | block(end_unit_pos: uv >= unit_pos) = 2
```

`has_more_before == 1` requires `before_sample.len() == 8`.

*Version rule (WP-192 fix round 1).* `reached_unkeyed` and `before_unkeyed`
are added inside `FACT_BLOB_FORMAT` 1 without bumping the format number
(WP-192 is unreleased; blobs written without these fields fail closed on decode).

#### Kind 22 — `directive_table` (`FACT_KIND_DIRECTIVE_TABLE`)

One per translation unit (stored in the TU's canonical main file blob,
referenced by shard section 40), built in **one single pass** over the TU's
tokens regardless of the number of directives (`m4.s0.directive_table_passes == 1`).
Omitted when no destination-closure identifier occurs in the translation unit
(U1 reads "no table" as "no capture"; N2).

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
Reach is credited transitively to every alias along an alias-of-alias or
qualified-alias chain, and to any alias through which a `using namespace`
directive's nominated name is written (WA4). `reached_unkeyed` is set when any
unit reached through the alias (or its chain) has no unit key (§2.2; WA3).
Every re-declaration of an alias is credited with the same reach (§2.2; WB2),
and is its own row. `context` is the namespace path of the scope declaring
the alias (through linkage and `export` blocks; empty for the global
namespace), absent (`0`) at block scope. A namespace alias has **no
linkage** ([basic.link]), so (`context`, `name`) is **not** its identity
across translation units: two file-scope `namespace GL = legacy::in;` in
two `.cpp` files are two aliases. U3 **must** join two kind-24 rows only
when:

- they are re-declarations of one alias that **one observer sees
  together** (that observer's rows with the same `context`, `name` and
  `target`, which it credits with the same reach; they may be in different
  files, a header's and a main file's); or
- they are **the same declaration** (the same file and `lo`) reported by
  different observers.

It **must not** join rows by (`context`, `name`) alone (WP-192 re-check c,
SF-c1: `a.cpp`'s `GL` reaching a moving `P` and `b.cpp`'s `GL` reaching a
staying `g` would both read "both", and the stayers' view chosen for
`a.cpp` names nothing once `P` has moved). A block-scope row joins only
the same declaration seen by other observers. Whatever view U3 chooses for
a joined alias **must** be declared before the alias in **every observer
that reports one of its rows**; where it is not, U3 refuses the alias
rather than choose (`09` §7 U3).

```
AliasesFact := aliases: list<AliasEntry>  non-empty; strictly ascending by (lo, hi, name)
AliasEntry  := name: bytes, lo: uv, hi: uv (lo < hi), target: list<bytes>,
               reached: list<digest>, reached_unkeyed: bool,
               context: opt<list<bytes>>   each component non-empty
```

*Version rule (WP-192 fix rounds 1 and 2).* `reached_unkeyed` (round 1) and
`context` (round 2) are added inside unreleased `FACT_BLOB_FORMAT` 1 without
bumping the format number; a row written before round 2 fails to decode
(truncated).

#### Kind 25 — `uncovered` (`FACT_KIND_UNCOVERED`)

Emitted for **every** owned file read by an observer — even with an empty
`ranges` list (SF3) — so the fold's per-file intersection drops any byte range
that at least one observer parsed (`09` §3.3, §9.4, §11.1). `unsubstituted_arg`
records macro arguments dropped at **any nesting depth**, including inside an
outer macro expansion (e.g. `LLVM_DEBUG(...)` under `NDEBUG`) and inner dropped
arguments pre-expanded inside a surviving outer argument (WA5). `unexpanded_macro`
spans the full `#define` directive (`hash..end`) so macro body identifiers are
collected. A stringised argument (`#X`) whose string survives the expansion
is not an unsubstituted argument: its spelling becomes a string literal, which
kind 26 records when it spells `from` (`STR(legacy::dbgs())`; `09` §9.4;
N-B3). One whose string is itself dropped (`DROP(#X)`) is.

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
(`generated`, `09` §10, §11.1). `referenced_keys` holds the keys under `from`
referenced from the file, including those a dependent reference resolves to only
in a specialisation (one key per instantiation's referent: WP-192 fix round 2,
WB1 class), as kind 27 does for a read-only file.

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

## 8. `slip migrate survey` and the survey report (M4-S0, WP-192)

### 8.1 Subcommand and flags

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
   files no observer read, and prints the 12-section report to stdout. A
   non-clean census (indeterminate keys or unparsed observers) still prints the
   diagnostic report and exits 0 (N6).

### 8.2 Report sections and JSON format (`slip.survey.v1`)

The report prints 12 sections in fixed order and headings (`09` §11.1):

| # | Heading | JSON key | Status in M4-S0 |
|---|---|---|---|
| 1 | `## 1. closure` | `closure` | complete (read-only users of movers + owned files entered only via read-only) |
| 2 | `## 2. stay set` | `stay_set` | S1, S2, S3, S6, S7 complete; S4 prints `pending M4-R2` (JSON includes `s4_list`), S5 prints `pending WP-196` (JSON includes `s5_list`; SF4) |
| 3 | `## 3. declared, never defined` | `declared_never_defined` | complete (S2 functions/variables + unimplemented classes) |
| 4 | `## 4. collisions` | `collisions` | `pending M4-R1b` |
| 5 | `## 5. macro audit` | `macro_audit` | complete (owned macros with `estimated_vote` status in text and JSON — SF5, crossing macros, read-only macros naming owned entities) |
| 6 | `## 6. generated` | `generated` | complete (`fragment`, `requalify`, `opens_root` for `--rebuilt` files) |
| 7 | `## 7. uncovered` | `uncovered` | complete (per-file intersection across observers, directory byte/range totals, raw-token affected identifiers, unread owned files on disk) |
| 8 | `## 8. strings, RTTI, symbols` | `strings_rtti_symbols` | complete (`string_literal`, `typeid_name`, `pretty_function`, `symbol_lookup`) |
| 9 | `## 9. operator bridges` | `operator_bridges` | complete (moving owned enums used with staying dependency operators + suggested `using` bridge; an operator use with a staying callee whose associated set is unknown, which may hold a moving enum, is listed once per operator and file as `operator, file: set unknown, check by hand` under `unknown: N uses`, JSON `unknown: [{operator, file}]`, never dropped: WP-192 re-check c, SF-c2) |
| 10 | `## 10. ADL watch list` | `adl_watch_list` | `pending WP-196` |
| 11 | `## 11. census` | `census` | complete (WP-166 census summary + `m4.s0.fact_bytes` and `m4.s0.directive_table_passes` totals in text and JSON; SF4) |
| 12 | `## 12. estimate` | `estimate` | complete (per-directory and total movers, stayers, rough `edits_expected` omitting R4 requalifications — N4, expected refusals) |

`--format json` emits a single deterministic JSON object with `"format": "slip.survey.v1"`,
`"from"`, `"to"`, `"basis"` (64-hex root digest), `"observers"`, and the 12 section
keys above. Both text and JSON outputs are byte-for-byte deterministic across `-j 1`
and `-j N`.

## Tests

- `crates/slip_model/tests/migrate.rs` — reader guards and round trips for
  `FactBlob`, built-in fact kinds `1..=6`, unknown future fact kinds, shard
  sections 40 (`facts`) and 41 (`consulted`), `BasisRoot` (`BASI`), all four
  basis parts, `Policy::parse`, `BasisLookup`, and unlisted section ids `35..=39`.
- `crates/slip_model/tests/migrate_survey.rs` — round trips and per-field reader
  guards for all 13 WP-192 survey fact kinds (`16..=28`) plus forward
  extensibility (`7`, `29`).
- `crates/slip_reduce/tests/fold.rs` — fold engine unit tests, fixed-point S7
  chains, pluggable `FoldRule` extensibility, `basis_stale` checks,
  consulted-entry negative-lookup remapping, and the 2,400-shard / 3,000-blob
  cost-guide benchmark plus lazy per-file part loading verification.
- `crates/slip_reduce/tests/survey.rs` — 12-section report unit tests (text and
  `slip.survey.v1` JSON), census aggregation (`slip.census.v1`), closure mover
  filtering, cross-observer S2 exclusion, uncovered intersection, and content
  digest rejection for WP-192 blobs.
- `crates/slip_refactor/tests/relocate_fold.rs` — end-to-end multi-observer C++
  parsing, raw fact extraction, blob deduplication (`facts-blob-written-once`)
  and fold tests covering every named test of WP-175.
- `crates/slip_refactor/tests/relocate_survey.rs` — 13 tests covering raw-fact
  invariance across all 13 survey fact kinds (`16..=28`) under differing
  policies/stay sets, `survey_directive_table_one_pass`
  (`m4.s0.directive_table_passes == 1`), row-level checks for every kind
  `16..=28` (WA1–WA5, MF1–MF3, SF1–SF3, O1–O6), and variant probes with every
  C++20 TU checked by `clang++-19 -std=c++20 -fsyntax-only`.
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
- S4 (ADL preservation) and S5 (destination collision detection) will plug into
  `FoldRule` and add fact kinds `>= 6` in later M4 packages without altering
  the formats specified here.
