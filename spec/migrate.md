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
| 6 | For built-in kinds `1..=6`, `row.payload` satisfies that kind's decoder and invariants | `Malformed` |
| 7 | For unknown kinds `kind >= 7`, `row.payload` is accepted verbatim | — |

Rule 7 guarantees forward extensibility: later packages (M4-F3, M4-F5, …) add
new fact kinds (`kind >= 7`) in the same shard section and the same `FactBlob`
format (`format = 1`) with no version change to existing blobs.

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
               | foreign_opening = 6 | conditional_split = 7
```

`conditional_split` (WP-194 fix round 2, ruling 3) is over a member's span:
the member's first and last tokens lie in different conditional groups, or
either lies inside a conditional directive line (read on the unit's
conditional map, `FileCondMap`, built from Kiln's preprocessing record). No
wrap may serve such a member (`09` §5.3 `conditional_split`); the fold reads
it here (§4.4, "Unservable stayer, no mover"), never from one unit's plan.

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
`FACT_BLOB_FORMAT`. `conditional_split = 7` (WP-194 fix round 2) is such a
code.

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

#### Kind 40 — `ns_wrap_meta` (`FACT_KIND_NS_WRAP_META` / `BASIS_EXT_NS_WRAP_META`, WP-194)

Records per-file namespace inline-flag observations under `rule.from` and
`rule.to`, and owned-macro root opening sites (`09` §5.3 `inline_reopening`,
`inline_mismatch`; §9.3 row 1):

```
NsWrapMetaFact    := inline_entries:    list<NsInlineFactEntry>   strictly ascending by (is_dest, rel_path)
                     owned_macro_sites: list<OwnedMacroSite>      strictly ascending by (def_file, def_lo, def_hi, open_offset)
NsInlineFactEntry := flags:    u8            bit 0 = is_dest, bit 1 = has_inline, bit 2 = has_non_inline,
                                             bit 3 = first_is_readonly (must be 0 when is_dest = 1); bits 4..7 = 0
                     rel_path: list<bytes>   non-empty segments relative to `from` / `to` ([] = root)
OwnedMacroSite    := def_file:    path       owned file defining the macro
                     def_lo:      uv
                     def_hi:      uv         def_lo < def_hi
                     open_offset: uv         opening byte offset in the blob's file
                     flags:       u8         bit 0 = header_exact, bit 1 = foreign; bits 2..7 = 0
                                             (any other value is malformed)
```

`header_exact` (WP-194 fix round 1, ruling 4) is `1` iff, in this TU, the
macro-written root header is exactly `[inline] namespace name {` (or its
nested form) as tokens of one expansion of an owned macro, or its brace is a
file byte and its name a copyable range (a file token, or an owned
object-like macro whose replacement is exactly the name), so a wrap can
reproduce it (`09` §5.1, header copy).

`foreign` (WP-194 fix round 2, ruling 2, N-B1) marks a row that is not a root
site: an owned object-like macro whose body holds the old root's name
(`#define NSNAME legacy`) and which this TU expands somewhere other than as
the name of an opening under `from` (`NSNAME::s()`, `#define STR(x) #x`
applied to it, a qualifier in another file). Renaming its definition would
rebind that use, so the fold refuses `macro_body` at every renaming expansion
of the macro (§4.4, "Foreign expansion"). A foreign row has `header_exact =
0` and `open_offset = 0` (malformed otherwise). The uses come from Kiln's
preprocessing record; with no record, or one that is not complete
(`PpRecord::is_complete`: truncated, location space exhausted, restored or
imported), they are not all known, and every owned root site's definition
gets a foreign row too (WP-194 fix round 3, ruling 4: fail closed).

At least one of `inline_entries` or `owned_macro_sites` must be non-empty.
The fold merges all kind-40 rows across observers into root basis extension
kind **40** (`BASIS_EXT_NS_WRAP_META`, omitted when empty):

```
NsWrapMetaBasis    := inline_entries:  list<NsInlineBasisEntry>   strictly ascending by rel_path
                      renaming_macros: list<RenamingMacroDef>     strictly ascending by (def_file, def_lo, def_hi)
NsInlineBasisEntry := flags:    u8            bit 0 = from_is_inline, bit 1 = from_first_readonly,
                                              bit 2 = dest_has_inline, bit 3 = dest_has_non_inline; bits 4..7 = 0
                      rel_path: list<bytes>
RenamingMacroDef   := def_file: path
                      def_lo:   uv
                      def_hi:   uv            def_lo < def_hi
                      movers:   list<digest>  strictly ascending (may be empty)
```

A `RenamingMacroDef` is emitted iff at least one observed expansion of that
owned macro definition has disposition `AllMovers` or `Mixed` and its root
carries no root-level refusal. `movers` (WP-194 fix round 1, ruling 3) is the
union, over every observer, of the subtree movers of each such renaming
expansion's root: the pins of a refusal in an expansion of stayers that no
wrap can serve (`09` §5.3, "a refusal pins something"); once they are pinned
no expansion renames the macro. Map observers
query it via `BasisLookup::root_extension(40)` (recording
`consult_root_ext_key(40)` in shard section 41 for both positive and negative
lookups).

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
- **M2 (`AllStayers`)**: at least one total stayer, zero total movers over
  every observer, and not enclosed by a `Mixed` opening (WP-194 fix round 3,
  ruling 3: skipped groups do not count; a group no observer parses is in no
  observer's program, so it holds nothing to move) (`runs` is empty, except below); and every opening of a root
  kept whole under "Empty pin sets" below. *WP-194 fix round 1, ruling 2:*
  an `AllStayers` opening whose root is written by an owned macro carries its
  maximal direct-stayer runs, built as a `Mixed` block's are (from every
  observer's members and the file's bytes), because a renaming expansion of
  that macro elsewhere makes the map wrap it whole (`09` §9.3 row 1); the map
  takes those runs and never rebuilds them from one unit's parse. A reader
  rejects runs only on an `AllMovers` block.
- **M3 (`Mixed`)**: otherwise — at least one stayer and one mover in the
  opening and its nested openings, or a nested opening holding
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
  `AllMovers` or `Mixed` block whose `owned_macro` holds in every reading (§2.2,
  kind 3): an owned `#define BEGIN_NS namespace legacy {` is renamed through the
  macro body's vote (`09` §9.3 row 1), so its blocks of movers refuse nothing,
  one of stayers is `AllStayers` and refuses nothing, and (WP-194) a `Mixed`
  block emits its `StayerRun`s with no block-level `MacroBody` refusal so M4-M1b
  wraps each run at tier 0 in the expanding file (`s13`). A read-only macro
  `Mixed` or `AllMovers` block still refuses `MacroBody` at the root.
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
- **Inexact owned macro** (WP-194 fix round 1, ruling 4). An owned macro one
  of whose root sites has `header_exact == 0` in some reading (kind 40)
  cannot be respelled by a wrap. When an expansion of it would need one (a
  `Mixed` root, or an `AllStayers` root while another expansion renames the
  macro), every expansion that would rename it (not `AllStayers`, no root
  refusal) refuses `macro_body` at `(open_offset, close_offset)` of its root,
  pinning the root's subtree movers, and no block of its subtree has runs; a
  root with no mover is kept whole as under "Empty pin sets". Once the pins
  hold, no expansion renames the macro and nothing is wrapped.
- **Foreign expansion** (WP-194 fix round 2, ruling 2). An owned macro with a
  `foreign` row (kind 40) in some reading is never renamed by its definition:
  every expansion that would rename it (not `AllStayers`, no root refusal)
  refuses `macro_body` at its root as under "Inexact owned macro", pinning
  the root's subtree movers.
- **No mover** (WP-194 fix round 3, ruling 3, replacing fix round 2's
  "unservable stayer" rule). A root whose subtree holds no mover over every
  observer is `AllStayers` with its whole subtree, whatever groups it skips and
  whatever its headers hold: nothing in its text is edited and nothing is
  refused for it (no wrap refusal, no `pin none`, no `inconsistent basis`).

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

**Per-file extension kind 41** (`BASIS_FILE_EXT_ROOT_MOVERS`, WP-194
fix round 2, ruling 3; widened by fix round 4, MF-D1): the subtree movers,
over every observer, of each renamed root opening of the file (`Mixed` or
`AllMovers`, kept whole by no fold rule) that has any (omitted when none has):

```
RootMovers   := roots: list<RootMoverSet>   non-empty, strictly ascending by open_offset
RootMoverSet := open_offset: uv             the root's BlockDecision.open_offset
                movers:      list<digest>   non-empty, strictly ascending
```

A wrap refusal inside a mixed root that no mover of the unit's own parse can
pin (the unit parsed no mover of that root: another observer did) pins these,
so no unit keeps a root whole that the basis calls mixed (`09` §5.3, "A
refusal pins something"). So does a first-opening refusal (`inline_reopening`,
`inline_mismatch`, §10.2) of an opening that holds no mover in the unit, when
its root holds none there either: its root is renamed by a mover another
observer parsed (WP-194 fix round 4, MF-D1, "every refusal cures": the claim
"no pin cures" is global, so it is decided from the basis, never from one
observer's parse). Map observers read it through the file part's extensions
(recording the per-file extension's consult key, §6.2).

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
  `operator_unknown`, or R5; `nested_opening` pins its root's movers since
  WP-194 fix round 5).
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
  `edits.subjects`). WP-194 fix round 5 (N-E3): the fold's `macro_body` of
  braces it reads as macro-written (`body_lo == open_offset` or `body_hi ==
  close_offset`, from body bounds a byte peek makes) is written
  `refuse(not_plain)` with the note `cause kiln/opening-header-tokens` when
  every token of the header and braces is a file token (`OpeningWriter::File`):
  no macro wrote them, the bytes are not the plain `{`/`}` (a digraph `<% %>`),
  and only Kiln's tokens of the header would say how to write it again
  (`docs/requests/kiln-workarounds.md` row 64). A wrap that must copy such a
  header (§10.2) refuses the same way.
- **A file read more than once (WP-194 fix round 5, ruling 2)**: an opening that
  needs rename, or an owned macro that votes, in a file this unit enters more
  than once (`slip_kiln::inclusions`: the main file and every `Entered` or
  `Imported` row; every file when the record is missing or incomplete), or
  written by an owned macro defined in such a file, refuses `include_split` at
  the opening's anchor with the note `cause kiln/per-inclusion-reading`,
  pinning the unit's movers of the root, the root's movers over every observer
  (kind 41) and the macro's movers (`RenamingMacro.movers`). Kiln does not
  record how each inclusion reads the edited bytes (one inclusion may read
  `legacy` as the namespace and another as a base class), so no edit is made
  from one inclusion's reading; `plan_wraps` does not rename such a root
  either (`kiln-workarounds.md` row 63).
- **Multi-component `--to` openings (`Reason::NestedOpening = 25`)**: when the
  replaced tail has more than one component (`--to acme::v2`) and `needs_rename`
  is true, `inline` openings and openings carrying written attributes (`[[...]]`,
  empty `[[]]`, GNU `__attribute__`, or macro-expanded attributes in the opening
  header; excluding out-of-header `#pragma` attributes) are refused with
  `Reason::NestedOpening` at the opening's anchor, pinning the unit's movers of
  the root with the root's movers over every observer (kind 41): keeping the
  root whole cures it (WP-194 fix round 5, ruling 4, SF-E2, reversing WP-193
  fix round 1 ruling 3's `pin none`); `pin none` only when the basis lists no
  mover of the root. Valid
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

## 10. M4-M1b wraps, runs, §5.3 refusals, and shared wrap routine (WP-194)

`crates/slip_refactor/src/relocate/wrap.rs` implements M4-M1b (`09` §5.1–§5.5,
§8, §9.3, §11.2–§11.3) and is invoked right after `plan_blocks` inside
`plan_unit`.

### 10.1 Shared wrap & header-copy routine (`08` §4.9 contract)

Two public entry points and one header-copy helper serve both M4-M1b and
`08` §4.9 `reopen(member, namespace_name)` rules 1–4:

```rust
pub const WRAP_CLOSE_RANK: u32 = 0;   // trailing half (Side::After, closing old / reopening outer)
pub const WRAP_REOPEN_RANK: u32 = 1;  // leading half (Side::Before, closing outer / reopening old)

/// One component of a namespace name, with the key of the namespace it names
/// (`None` when the caller has none: the migration passes unkeyed names).
pub struct NameComponent { pub text: Vec<u8>, pub key: Option<KeyId> }

pub enum EmptyBlocks {
    Keep,     // M3: always write both halves
    RootOnly, // `09` §5.1 M4: omit a half at the root's own, file-written opening
    Avoid,    // `08` §4.9 rule 1: no empty block at any level of the chain
}

pub fn build_header_copy_pieces(
    unit: &Unit<'_>,
    opening: &ChainOpening,
    name_override: Option<&[NameComponent]>,
) -> Result<Vec<Piece>, String>;

pub fn plan_wrap(
    unit: &Unit<'_>,
    chain: &[ChainOpening],
    target: &WrapTarget,
    outer_name: &[NameComponent],
    reopen_name: &[NameComponent],
    empty_blocks: EmptyBlocks,
    cond_map: &FileCondMap,
) -> Result<WrapPlan, String>;

pub fn plan_wrap_member(
    unit: &Unit<'_>,
    member: DeclId,
    root_opening: DeclId,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    outer_name: &[NameComponent],
    reopen_name: &[NameComponent],
    subjects: Vec<Digest>,
    empty_blocks: EmptyBlocks,
) -> Result<WrapPlan, String>;
```

A name piece (`Piece::Identifier`) carries its component's key; `"::"`
between components is a `Piece::Text`.

Contract:
1. **Header copy (`build_header_copy_pieces`):** Copies the opening's own
   source header bytes `[open_offset, body_lo)` using `Piece::Copy` (replacing
   only the root opening's name span with `Piece::Identifier` / `"::"` for
   `name_override`), preserving `inline`, C++17 `[[...]]`, GNU `__attribute__`,
   macro attributes, and C++20 nested form (`namespace a::b {` is one brace).
   A header is copied only when its brace is a file byte and its name has a
   copyable range (a file token, or an owned object-like macro whose
   replacement is exactly the name, `#define NS legacy`): the copy is then the
   source's bytes. When the opening is written by an owned macro (`BEGIN_NS`)
   whose header is exactly `[inline] namespace name {` (or its nested form),
   the header is respelled from those tokens, `inline` kept (`09` §9.3 row 1).
   Any other macro-written header refuses `macro_body` (the detail names the
   token that is not the header's), and a copied header holding a
   directive (`#` at the start of a line, `%:`) refuses `directive` (WP-194
   fix round 1, rulings 4 and 5). A `_Pragma` operator in a header is class D's
   (below, `directive`): Kiln's record shows it as a builtin's expansion (WP-194
   fix round 3, ruling 6; no text match).
   **Who writes an opening** is one predicate (`OpeningWriter`, ruling 1),
   shared by `plan_blocks` and `plan_wraps`: `File` when every token of the
   header is a file token; `OwnedMacro` when every macro token's whole
   expansion chain (each macro's definition and each invocation, to the
   file) is in owned files; `OtherMacro` otherwise.
2. **Closing/reopening halves (`plan_wrap`):** Emits one `}` per opening in
   `chain` (nested form is one entry = one `}`), followed by each opening's
   header copy in outermost-to-innermost order, separated by spaces. Leading
   half uses `Side::Before`, `rank = WRAP_REOPEN_RANK (1)`, `at = first_tok.lo`,
   bound to `first_tok`. Trailing half uses `Side::After`,
   `rank = WRAP_CLOSE_RANK (0)`, bound to `last_tok`, with `at = last_tok.hi`
   for normal declarations and `at = next_line_after_directive` for `#include`
   directives (`spec/edits.md` §4.2). Two-half wraps are grouped in one
   `insert_groups` entry (`[GroupMember::Insert(lead), GroupMember::Insert(trail)]`)
   so apply/reduce never lands half a wrap.
3. **M4 omissions (`09` §5.1 M4):** Under `EmptyBlocks::RootOnly`, permitted
   ONLY when `chain.len() == 1` (root opening only — NEVER below the root), the
   root's writer is `File`, and the bytes between `{` and `lead_at` (or `trail_at`
   and `}`) consist solely of ASCII whitespace and C++ comments in the exact
   same conditional group (`cond_map.cond_group`). When leading half is
   omitted, `plan_blocks` keeps the root opening's name (`legacy`) via
   `m4_leading_omitted_for_root`. Under `EmptyBlocks::Avoid` (`08` §4.9
   rule 1) a run first (last) in an opening at any level moves its half before
   that opening's header (after its closing brace), closing and reopening one
   level fewer, and the half is omitted at the root; a level a macro writes
   keeps its half.
4. **Single-member entry (`plan_wrap_member`):** Walks lexical contexts from
   `member` up to `root_opening`, refuses `Reason::LinkageBlock` if enclosed by
   a braced `LinkageSpec`/`Export` (`08` §4.9 rule 4), refuses `Reason::NotOwned`
   when an opening of the chain is in a file `ownership` does not own (by
   `subject_path`), refuses `Reason::MacroBody` when an opening's writer is
   `OtherMacro` or an owned macro's header is inexact, `Reason::Directive`
   when a copied header holds a directive, `Reason::Crossing` /
   `Reason::MacroBody` if `member`'s extent is not a clean tier-0 file range,
   and delegates to `plan_wrap`. `08` §4.9 maps its reason names to these.

### 10.2 `plan_wraps` and §5.3 refusals

`plan_wraps` skips wrapping any opening whose root opening is not editable by
`plan_blocks` (read-only macro / crossing / W2-refused) or carries a block-level
refusal. For each `Mixed` opening (and each `AllStayers` opening under a
renaming owned macro per `09` §9.3 row 1, `p05b`), `plan_wraps` reads runs from
`decision.runs` (for `AllStayers` under an owned macro too: §4.4, the fold's
runs, never this unit's parse), skips any run lying in a skipped conditional group of this
observer (`09` §5.2), and enforces every §5.3 refusal with its exact reason,
anchor, and pin set:

| Reason (`spec/edits.md` §4.2) | Condition | Anchor | Pin set |
|---|---|---|---|
| `macro_body` (1) | An opening of the chain written by a macro (`OtherMacro`), an owned macro whose header is not exactly `[inline] namespace name {` (detail: the extra token), or partial-macro stayer member inside one macro body | Outermost macro invocation | Block/root movers; for an `AllStayers` owned-macro root, the basis's `RenamingMacro.movers` |
| `crossing` (3) | Stayer declaration starts inside macro and ends outside it (or vice versa) | Outermost macro invocation / start token | Block/root movers |
| `directive` (10) | `#include` directive has no terminating line ending, or a directive (`#` at a line start, `%:`) in a copied header `[open_offset, body_lo)`, or (WP-194 fix rounds 2 and 3, ruling 1, **class D: a copy means what its source meant**) a header written again at an insertion (copied, or respelled from an owned macro) that would not mean the same there: (a) Kiln's record is missing or incomplete (`PpRecord::is_complete`); (b) the header expands a builtin (`_Pragma`, `__LINE__`, `__COUNTER__`); or (c) a `#define`, `#undef` or `pop_macro` between the header (`open_offset`) and the insertion, in that inclusion of the file or in a file it includes there, names an identifier the header spells: a name of the namespaces it opens (the AST), `namespace`, `inline`, `export`, a name the wrap writes in it (`rule.to`'s components), and, for a copy, the name and every replacement-list identifier (Kiln's definition tokens) of every expansion in it, nested ones included. Where Kiln's records do not give every identifier the header spells (an expansion with argument tokens, a replacement list that pastes with `##`, an attribute whose tokens are not all one argument-free expansion's replacement list of whole attribute-specifiers, or, for a copy, header bytes other than ASCII letters, digits, `_`, `:`, blanks and a final `{`, since Kiln drops an unknown attribute with no record: `kiln-workarounds.md` row 3), any such event in the window refuses. All read from Kiln's records (AST names and attributes, expansion and definition records, `#define`/`#undef` rows, `pop_macro` stack events), never by lexing; the byte check decides no token, it only fails closed | `#` token / opening header start | Block/root movers |
| `include_split` (24) | `#include` at member level holding both stayers and movers, or cross-observer/cross-inclusion split | `#` token of `#include` | Basis refusal pins (movers in that `#include`) |
| `unkeyed_unit` (26) | Unkeyed member unit inside block | Opening / member first token | Basis refusal pins |
| `mixed_expansion` (32) | One macro invocation expands both a stayer and a mover | Invocation name token | Basis refusal pins (movers in that expansion) |
| `mixed_declaration` (33) | Multi-declarator declaration (`int s = 1, m = 2;`) holding both stayer and mover | First token of declaration | Basis refusal pins (only movers in that declaration) |
| `conditional_split` (34) | Leading and trailing insertion offsets lie in different conditional groups (or strictly inside a conditional directive) | First token of run | Block/root movers; for an `AllStayers` owned-macro root, the basis's `RenamingMacro.movers` |
| `inline_reopening` (35) | (Whether an opening writes `inline` is `slip_kiln::openings::written_inline`, from Kiln's records alone (WP-194 fix round 5, ruling 1; no byte or token reading): an opening of a non-inline entity is `Plain` (a theorem: Kiln rejects `inline` on an extension of a non-inline namespace, and an observer with errors fails the fold), an inline entity's first declaration is `Inline`, and every other opening is `Unknown`, cause `kiln/written-inline` (Kiln WP-3850). This row is an opening that is a culprit under every answer the `Unknown` openings could have; until WP-3850 no extension of an inline namespace is `Plain`, so the row is reached only through row 36, whose refusal carries the note `cause kiln/written-inline`.) Owned non-inline reopening of a namespace semantically inline under `rule.from` whose first opening is in a read-only file (`NsWrapMetaBasis`) and whose subtree has movers, or (WP-194 fix round 4) that has none in the unit and lands in `acme` by the basis; or (WP-194 fix round 2, rulings 5 and 6, the **first-opening rule**) for a namespace under `rule.from` whose openings in this unit disagree on the written `inline` keyword, in a target (`acme`, `legacy`) the first opening in this unit's order that lands there does not write `inline`. An opening lands by the basis: not owned, or its root not renamed, in `legacy`; else by its own block's disposition (`AllMovers`: `acme`; `AllStayers`: `legacy`; `Mixed`: both). An empty opening counts (spec row 35) | Opening header start (`opening_anchor`) | For `legacy`: the openings landing in `acme` before the first one landing in `legacy`; for `acme`: the plain openings landing in `acme` before the first inline one landing there (all, if none). Each pins its movers (an opening with none in the unit its root's, then kind 41's: the root's over every observer, fix round 4) |
| `not_owned` (5) | `plan_wrap_member` (`08` §4.9): an opening of the chain is not in an owned file | Opening header start | Member subjects |
| `inline_mismatch` (36) | Owned opening under `rule.from` whose `inline` flag disagrees with an opening at the same relative path under `rule.to` (`NsWrapMetaBasis`) and whose subtree has movers, or (WP-194 fix round 4) that has none in the unit and lands in `acme` by the basis (an empty opening in a renamed root, or one whose movers another observer parses); or (WP-194 fix round 3, ruling 2; fix round 5: `Unknown`, note `cause kiln/written-inline`) the first-opening rule needs an opening whose `inline` reads `Unclear`: the owned reopening of pass 1 (first opening read-only), or, in the first-opening rule, an opening that is a culprit under some answer of the `Unclear` openings but not under every answer (an `Unclear` first declaration in the unit answers with the AST flag, its own keyword; every other `Unclear` opening is checked both ways; past 10 such openings, every opening landing in `acme` refuses, and once pinned none does). With no mover to pin over every observer, the refusal's note names the user action: write `inline` on the opening (or, against `rule.to`'s namespace, remove it or make the two agree) | Opening header start (`opening_anchor`) | Opening subtree movers; with none in the unit, the root's, then kind 41's (fix round 4) |
| `linkage_block` (37) | Braced linkage specification (`extern "C" { ... }`) holding both stayer and mover | `extern` token | Basis refusal pins (only movers in that linkage block) |

**Invariant (WP-194 fix round 1, ruling 3; fix round 2, ruling 3; fix round
4, MF-D1).** `plan_wraps` never emits a refusal with an empty pin set (`pin
none`) where a pin could cure it: the pins are the block's movers, else the
root's, else the basis's movers of the root (kind 41), and a wrap refusal in a
mixed root that finds none is an error in the planner (`inconsistent basis`).
Keep-whole is the fold's decision (§4.4), never one unit's. **Every refusal
cures** (fix round 4): a claim that no pin cures is global, so it is decided
from the basis and never from one observer's parse ("this observer parsed no
mover" is not "no pin cures"); a per-observer `pin none` would absorb every
other observer's pins in the join (§8.3). The inline refusals (pass 1 and the
first-opening rule) of an opening that holds no mover in the unit refuse when
the opening lands in `acme` by the basis, pinning the root's movers in the
unit, else over every observer (kind 41). Fix round 5 (MF-E1): the pins are
always the unit's movers (of the opening, else of its root) together with the
root's movers over every observer (kind 41), so one round cures; and
`nested_opening` pins the same way (§9). Exempt: an inline refusal whose root the basis
lists no mover of in any observer (a root that declares no entity is
`AllMovers`, so it is renamed whole): it pins nothing and its claim note names
the user action ("write `inline` on this opening", or, for `inline_mismatch`
against `rule.to`'s namespace, "remove this opening, or make the two agree").
A root with stayers and no mover over every observer is `AllStayers` (fix
round 3, ruling 3), never renamed, so no refusal of it exists.

### 10.3 Counters (`m4.m1b.*`)

| Counter | Definition |
|---|---|
| `m4.m1b.runs` | Stayer runs inspected by `plan_wraps` in this observer (excluding skipped conditional groups) |
| `m4.m1b.wraps` | Wraps emitted (1-half M4 or 2-half grouped wraps) |
| `m4.m1b.insertions` | Total insertion claims emitted by `plan_wraps` |
| `m4.m1b.m4_omissions` | Wrap halves omitted by M4 at root openings |
| `m4.m1b.refused` | `refuse` claims emitted by `plan_wraps` (§5.3 refusals) |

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
- `crates/slip_refactor/tests/relocate_wraps.rs` — M4-M1b end-to-end driver
  verification across all 28 `INDEX.md` `M4-M1b` cases, direct calls to
  `plan_wrap_member` and `plan_wrap`, owned-macro `s13` full wrap, 31
  adversarial variant probes (M3/M4, header copies, `#include`s, macro members,
  conditionals, cross-observer inline refusals, multi-declarators, linkage
  blocks, atomic `insert_groups` + `Cause::WithGroup`, and `consult_root_ext_key(40)`).
- `crates/slip_refactor/tests/relocate_wraps_fr1.rs` — WP-194 fix round 1:
  the variants of the four bug classes (one fact at two sites, a fact from
  one unit's parse, a refusal that does not cure, bytes not the source's),
  each checked by clang (`clang++-19 -fsyntax-only`) in every `-D` view
  before and after, and each run through its cure loop to convergence; the
  exact owned-macro full wrap (`p04c`), the respelled `inline` header, the
  shared-offset write order (`p08`, `p08b`), and `08` §4.9 rules 1, 2 and 4.
- `crates/slip_refactor/tests/relocate_cost.rs` — `#[ignore]`, by hand in
  release mode: the map cost (round 0, fold, round 1) and peak RSS of the
  migration on LLVM `lib/Support` (the cost guide's 10% budget).

## Open questions

- When WP-150 stage 3's ownership join lands on `main`, `ownership` folding in
  `slip_reduce::fold` can consume the shared join helper directly without
  changing `FactBlob` or shard section 40.
- S4 (ADL preservation) and S5 (destination collision detection) will plug into
  `FoldRule` and add fact kinds `>= 6` in later M4 packages without altering
  the formats specified here.
