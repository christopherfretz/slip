# Namespace migration: raw facts, fact blobs, the fold engine and the basis

> Status: draft. Introduced by work package WP-175 (M4-F2); extended by WP-193 (M4-M1a);
> survey raw facts, report and `slip migrate survey` added by WP-192 (M4-S0).
> Design rationale: `docs/design/09-namespace-migration.md` §3.1–§3.5, §4, §5.1–§5.2, §5.5, §8, §9.1–§9.4, §11.1–§11.3 and §14.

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

### 1.1 The closed-world premise

`slip plan --closed-world` and `slip migrate run --db ... --closed-world`
record the operator's declaration that every translation unit that can
include or import the run's owned files is among the plan's observers.
The stored plan identifies that exact observer set. Using an existing
`--plan` inherits its declaration. Neither selecting a subset of observers
nor opening a previous plan adds the premise. Verify uses it only with
complete coverage of the stored observer set (`spec/verify.md` §1).

The plan, migration and verification reports state the premise. Verify also
reports whether it could use the premise for the requested selection. The
LLVM corpus targets that provide a whole slice declare the premise on the
plan for that slice. An explicit target exclusion or a missing closure
entry in the compilation database leaves the target's plan open-world.

The premise changes verify's comparison and its outcome tier, and one rule of
the fold: S2 for class allocation functions (§4.3 step 3). Raw facts, every
other rule of the fold and the edits are the same in both worlds.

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
| 6 | For built-in kinds `1..=7`, `16..=29` and `32..=36`, `row.payload` satisfies that kind's decoder and invariants | `Malformed` |
| 7 | For other kinds (`8..=15`, `30..=31` and `>= 37`), `row.payload` is accepted verbatim | — |

Rule 7 guarantees forward extensibility: later packages add new fact kinds in
the same shard section and the same `FactBlob` format (`format = 1`) with no
version change to existing blobs.

Kind 32 (WP-193 fix round 2) rides rule 7 by design: a reader older than it
accepts the row verbatim and ignores it, so it neither fails on a blob that
carries one nor runs the destination checks (§4.6) that the row feeds. That is
the format's promise, not an oversight; a run is folded by one build, which
writes and reads its own rows. (Fix round 3 appended `openings` to the kind-32
payload; a fix-round-2 reader rejects such a row as `Malformed` under rule 6,
which fails closed. Kind 32 has not been released, so the format number is not
bumped.)

### 2.2 Built-in fact kinds (`1..=7`, `16..=29`, `32..=38`, `41`, `42`)

#### Kind 1 — `ownership` (`FACT_KIND_OWNERSHIP`)

Records entities under `from` observed in `file`, read from `slip_digest`'s
`Output::made` and `Output::fixed` (`FixedAs::M`) lists
(`spec/landed/verify/WP-146.md`), together with:

- explicit and partial template specialisations under `from`, classified by
  `spec/verify.md` §2.1 (`Keys::owned`),
- written deduction guides under `from`, classified by `Keys::owned` of the
  template they guide (`09` §4 S1); one that the front end made is no unit
  and has its template's ([WP-993](landed/migrate/WP-993.md)), and
- internal-linkage / unnamed-namespace units under `from` (which are omitted
  from `made`/`fixed`), stored separately in `local` under the entity's first
  declaring file so unrelated translation units defining the same local name
  stay independent (`local_unit_key(key, file) = H("slip.migrate.local_unit.v1",
  key ‖ bytes(file))`; `09` §8), and
- every program-wide endpoint of a friend edge (kind 4, WB4 and WJ3)
  absent from the lists above. File the endpoint under its declaration's
  file and mark it `dependency` iff `Keys::owned` says it is a dependency.
  TU-local endpoints are in `local`. The members fact records the text a
  hidden friend contributes at its class's spans (kind 3). Definitions
  contained in those spans follow the class through physical placement
  (kind 34). Separate bindings participate in S7.

```
OwnershipFact  := entities: list<OwnershipEntry>   program-wide; strictly ascending by `key`
                  local:    list<OwnershipEntry>   TU-local declared in this file; strictly ascending by `key`; disjoint from `entities`
OwnershipEntry := key:            digest           pre-image KeyId under `from`
                  kind:           KeyKind          spec/digest-kinds.md §3.1
                  flags:          u8               bit 0 `dependency`: 0 = owned/rebuilt, 1 = dependency (S1);
                                                   bit 1 `not_unit`: 1 iff the entity is not its own namespace-scope unit;
                                                   bit 2 `has_unit`: 1 iff `unit` follows (only with bit 1);
                                                   bit 3 `has_designator`: 1 iff `designator` follows `unit`;
                                                   bit 4 `no_designator`: 1 iff the extractor determined the entity has no designator;
                                                   bit 5 `rebuilt_opening`: 1 iff the owned entity lies in a **rebuilt root** (it, or a member whose unit it is), or a declarative written name of the entity is qualified through `--from` with a rebuilt-spelled chain component (WP-254, OWN-G3; designs 254r §1.2 and 254r2 §2; forbidden with bit 0). A rebuilt root is a root `--from` opening whose name token is rebuilt-spelled or which lies in a rebuilt file: its opening class is `RebuiltRoot` (§4.3 S1g, the table there). The bit has three sources, each total over a Kiln table and none consulting another: (1) the units a rebuilt root's members write, by the one derivation of a member's units (`members.rs::member_units`) over the opening; (2) each declaration whose lexical context reaches a rebuilt root; (3) **B-qual**, every row of Kiln's written-ref table, once, classed by an exhaustive match on its role: a declarative row (`Redecl`, `SpecTarget`, `Elaborated`: a declarator-id, a class head, a friend, an explicit specialization's or instantiation's target, at any scope) binds its entity through the components of its qualifier (`Nns` rows) that name namespaces on the `--from` chain, which count only when one of them is the `--from` namespace itself, and through the root `--from` opening that lexically encloses the row; when any of those is rebuilt, the row holds its entity and that entity's unit, the unit of every non-namespace qualifier component under `--from`, and, for a `SpecTarget` row, each specialization of its entity. A row that holds nothing is counted (`m4.own.bqual_unattributed`). A qualifier reached through a namespace alias or a using-directive writes no `--from` component and binds nothing (a reference, WP-249's K2). A token is spelled in a file when Kiln's `spelling_loc` of the token (a file token, a macro-body or macro-argument token) is in it, or, for a token made by `##`, when the `#define` of the pasting macro is spelled in it; a row Kiln marks `REF_INEXACT` or whose range is faulty, and any other origin, is spelled in no listed file. No token's expansion location decides (an opening's file, `W` in §4.3, is the expansion file of its start, P1's reading). A declaration with no binding token under `--from` (a friend in a TU-scope class that is not qualified, so N2 of review 254 b) never sets the bit;
                                                   bits 3 and 4 are mutually exclusive; bits 6..7 zero (malformed otherwise)
                  unit:           digest           present iff bit 2: the unit id of the unit whose text writes the entity
                  designator:     Designator       present iff bit 3 (`slip_model::designator`, below)
                  name:           str              non-empty qualified display name
                  namespace_path: list<bytes>      enclosing namespace path (components non-empty, no NUL)

Designator     := scope:    list<ScopeSeg>         enclosing semantic namespaces, outermost first; empty = global
                  name:     keys::Name             forms `Identifier` (1), `Operator` (2), `LiteralOperator` (6) only
                  spelling: bytes                  Kiln's `AstNames::write_name` of the simple name (`f`, `operator<<`, `operator""_x`)
                  how:      u8                     0 = `declared`, 1 = `block_first`, 2 = `friend_first`, 3 = `using_decl`
ScopeSeg       := flags:    u8                     bit 0 `inline`, bit 1 `unnamed`; bits 2..7 zero
                  name:     bytes                  empty iff `unnamed`, non-empty without NUL otherwise
```

At least one of `entities` or `local` must be non-empty.

**Designators (`slip_model::designator`, `slip_digest::Keys::designator`, WP-224 / 224r §1).**
A current extractor sets exactly one of bit 3 (`has_designator`) or bit 4
(`no_designator`) on every `OwnershipEntry`. An entry with neither bit set comes
from an older blob: if the policy contains any non-`@`, non-wildcard `stay` or
`moves` entry and the fold encounters such an entry, the fold fails closed with
`FoldError::BlobWithoutDesignators` naming the file (no silent under-binding).
A blob written before namespace-scope using-declarators were designated (P-a,
before the ruling on P-b's stop) sets `no_designator` on them: a name target
under-binds such a using-declaration with no error, and verify still rejects an
image that moves it, since its binding is the pre-image's `slip units --name`
(`spec/verify.md` §2.3).
`Keys::designator` builds `Designator` strictly from Kiln's AST/key/declaration
records (never by parsing or splitting printed names):

- Namespace-scope functions, variables, classes, enums, aliases, concepts,
  namespace aliases, and function/class/variable/alias templates (including
  operator and literal-operator functions/templates): semantic enclosing
  namespace chain (`scope`), unmapped `plain_name` (`name`) and Kiln's
  `AstNames::write_name` (`spelling`), `how = declared`.
- Explicit specialisations, partial specialisations, and written deduction
  guides: their primary template's `Designator` (so `operator< <X>` has name
  `operator(<)`, never `operator<<`).
- Entities first declared at block scope (`Keys::is_local_extern`): innermost
  enclosing namespace's `scope`, their name/spelling, `how = block_first`.
- Friends with no namespace-scope declaration (hidden friends, pattern friends):
  the semantic namespace they belong to, their name/spelling, `how = friend_first`.
- Using-declarators at namespace scope (each declarator of `using a::f, a::g;`
  is its own using-declaration in Kiln, and its own unit): the namespace that
  holds the using-declaration (`scope`), the name it introduces (Kiln's name of
  the using-declaration, `plain_name`, never its label) and its spelling, `how
  = using_decl`. Qualified lookup of `scope::name` finds what the
  using-declaration introduces ([namespace.udecl], [namespace.qual]), so a name
  target binds it with every other unit of that name (ruling on P-b's stop).
- Unnamed classes or enums named by a typedef or declarator (`Name::UnnamedBy`):
  semantic `scope`, the naming identifier, `how = declared`.
- TU-local entities (`static`, in unnamed namespaces): as their form above, with
  unnamed namespace segments carrying bit 1 (`unnamed`).
- Class members (constructors, destructors, conversion functions, member
  specialisations, anonymous-union members), scoped enumerators, closure types,
  other unnamed classes/enums (`UnnamedOrdinal`, `Local`), content-keyed units
  (`static_assert`, using-directives, `using enum`, `asm`), using-declarations
  at class or block scope, shadows, decompositions, and structured bindings:
  **no designator** (`no_designator`). An enumerator that a namespace has only
  through `using enum` is designated by nothing there: `stay ns::Red` fails
  closed (`PolicyNamesNothing`).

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
builtins and template patterns), and explicitly instantiated classes (below),
declared in owned (non-read-only) files (S2).
The pattern of a namespace-scope function template or variable template (not a
member's, not a hidden friend's) is recorded, keyed by its template: a template
declared only (`template <class T> int tf(T *);`, `template <class T> extern int
vt;`, defined and explicitly instantiated in a library not rebuilt) is in
`declared_only` whether or not an observer instantiates it, and one whose
pattern has a body (or initialiser) is `defined` (WP-175 fix round 9, from
WP-197; before, only its used instantiations recorded it, so S2 held it in the
runs that used it only).
Deleted, defaulted and pure-virtual functions count as defined; `extern template`
explicit instantiation declarations do not. A function with a body in this
translation unit that an explicit instantiation declaration governs (Kiln's
`Ast::governing_explicit_inst_kind`: its own, or its innermost explicitly
instantiated enclosing class's, honouring `exclude_from_explicit_instantiation`)
is declared only: this translation unit does not emit it ([temp.explicit]/11;
WP-217 fix round 2). A function defaulted on its first declaration is not
user-provided and is emitted with every use, so it counts as defined whatever
governs it. Where Kiln's record does not answer (a function instantiated from a
pattern with no template link), the extract refuses (`kiln/explicit-inst`).
An implicit instantiation of a function template, or a member of an implicit
instantiation, that Kiln's emission query answers `OnUse(ImplicitInstantiation)`
(`fn_emission`, Kiln WP-3867: every translation unit that uses it emits it from
its pattern's body), with that body in an owned file, is recorded in neither
`defined` nor `declared_only_members`, whether this translation unit instantiated
it or not (WP-295, D-B): its definition moves with its template, and a unit's
discardable copy does not provide the symbol to another observer that needs it
from elsewhere (W-5). Under an explicit instantiation declaration the answer is
`Elsewhere(ExplicitInstDeclaration)`, and with no pattern body here
`Elsewhere(NoDefinition)`: declared only, as above. An `Unknown(…)` answer for an
instantiation fails the extract (`unit_unknown: kiln/emission: <reason>`).
A class's own symbols (its vtable group: vtable, VTT, construction vtables and
typeinfo) are recorded through the class, by Kiln's `vtable_emission` on its first
declaration (WP-295, D-B; ledger row 43; WP-217-I read only the class's own
explicit instantiation kind and over-pinned a class with no vtable):
`Always(WeakOdr)` (an explicit instantiation definition, `template struct
TM<int>;`) puts its key in `defined`; `Elsewhere(ExplicitInstDeclaration)`
(`extern template struct TM<int>;`, itself or an enclosing class) makes it a
`DeclaredOnlyMember` of its primary template's unit (or enclosing class's unit)
with `is_virtual` set, so that unit stays unless some observer records the class
`defined`; `Unknown(…)` fails the extract (`unit_unknown: kiln/emission`); any
other answer, a class with no vtable included, records nothing (a vtable whose key
function is defined elsewhere is held by that function's own record). A class
under an explicit instantiation declaration that has no key, or whose unit has
none, fails the extract (`unit_unknown: class_key`); one under a definition with no
key records nothing (a missing `defined` record can only hold more). A function with external linkage
under `from`, declared in an owned file with `gnu_inline` on any declaration,
fails the extract (`unit_unknown: kiln/emission: gnu_inline: <name>`): its
definition is not emitted here. Open (ledger row 43): a pure function counts as
defined even when its body is in a library the plan does not rebuild (WA-3).
W-5 (an implicit instantiation's definition counted as providing the symbol to
every observer, though observers are not one link unit) is closed by WP-295.
Open (ledger row 44, G-1): no record ties a unit to the symbols whose mangled
names mention it, so a unit named in the signature of a function or static data
member defined in no plan translation unit (`int g(legacy::X);` with `g`'s body in
a library) moves, inside `from` or outside it, and the post-image does not link.
Class members, implicit/explicit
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

DeclaredOnlyMember := member:     digest                               pre-image KeyId of the class member, or of an explicitly instantiated class (`member != unit`)
                      unit:       digest                               pre-image KeyId of its enclosing namespace-scope class unit
                      is_virtual: bool                                 1 iff virtual (written or overriding), or a class (its vtable group)
                      name:       string                               the member's qualified display name, for the stay explanation only (never compared)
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
listed in `outside`: status `outside_opening` (`09` §5.1 M7). A hidden
entity written by a friend declaration is recorded as a member at each
of its class's spans (and in `outside` with a class there).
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

**Using-declarations and lookup (WP-P1, design 227r).** A namespace-scope using-declaration is tied to nothing by its position. What must stay on its side is decided per use, from the route by which lookup found it: fact kind 7 (`lookup_holds`), below.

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
land inside another declaration. Before that check, the units that share one
macro invocation's text are one text (WP-221): a member span with an end
written by a macro holds the file range of the outermost invocation holding
that end (Kiln's expansion span), so the spans of declarations an invocation
writes overlap (`LLVM_DECLARE_ENUM_AS_BITMASK(E, L);` writes two explicit
specialisations, the second ending at the `;` after the invocation). Every span
that holds one invocation's text, linked transitively, is recorded at the union
of the group's spans, with every unit, barrier and keyless row of the group;
an overlap no invocation explains still fails closed. **Macro-written
using-directives, namespace aliases, using-declarations and using-enum
declarations (WP-228):** an owned macro-written `UsingDirective` or
`NamespaceAlias` at namespace scope under `from` targets a namespace (handled
by U1/U3 rather than R2/R7 entity requalification), so whenever its target
namespace `N` is under `from` — whether written relatively (`inner`) or
globally (`::from::inner`) — it holds at its span every keyed unit lexically
declared in `N` (or a nested namespace of `N`, through transparent linkage or
`export` blocks) before it, plus every namespace alias under `from` in its
target or qualifier and along each alias's transitive `using_target` chain. A
macro-written `Using` or `UsingEnum` targets a keyed entity: it ties every
namespace alias under `from` in its qualifier (and along each alias's transitive
`using_target` chain), and when unqualified (`using enum E;`) or relatively
qualified, it holds at its span the namespace-scope units of its targets under
`from` (and any qualifying type under `from`, or the qualifying namespace's
prior keyed units when no target lies under it, e.g. re-exporting an external
name), while a globally qualified `using ::from::…;` or `using enum ::from::…;`
is left untied to its entity targets because a global entity path resolves
identically from `from` and `to` and votes unanimously at tier 2 (preserving
`LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()`). External targets (`::ext`) and
non-macro declarations tie nothing; block-scope macro-written aliases and
directives are out of scope (namespace-scope limit; the non-macro control fails
the same way). The extract fails closed with `unit_unknown`
when any target or qualifying namespace `N` under `from` required by a
macro-written `UsingDirective`, `NamespaceAlias`, or relative `Using` /
`UsingEnum` has no keyed unit declared before it or holds a prior unkeyed
indeterminate unit (`unit_key_why == Err(Some(_))`), when Kiln's target,
qualifier, `RefRole::UsingDirective`, or `RefRole::NamespaceAlias`
written-reference record for the declaration is missing, or when a directive
target or alias chain exceeds 256 hops or ends at a non-`Namespace`. Because
these ties are expanded onto member
spans after macro-span merging, the dependency counts whether the macro's span
is shared with another declaration or stands alone. A declaration written
inside another declaration (a member of a class, a local of a function: its
Kiln lexical context is that declaration) is never a member of an opening; one
reached for an opening that does not hold the enclosing declaration fails the
extract closed (`unit_unknown: member_outside_its_declaration: …`; Kiln request
KM1, ledger row 46):

```
MembersFact      := openings: list<NamespaceOpening>   strictly ascending by (open_offset, namespace_path, in_included_root, name)
                    outside:  list<digest>             strictly ascending; at least one of `openings` and `outside` non-empty
NamespaceOpening := namespace_path:    list<bytes>     non-empty; components non-empty, no NUL
                    flags:             u8              bit 0 `is_inline`; bit 1 `owned_macro`; bit 2 `name` present; bit 3 `unnamed` present; bit 4 `macro_placements` present; bits 5..7 zero (malformed otherwise)
                    open_offset:       uv              file byte offset of opening start
                    body_lo:           uv              byte offset immediately after the `{` token
                    body_hi:           uv              byte offset of the `}` token
                    close_offset:      uv              byte offset immediately after `}`
                    name:              (uv, uv)        iff flags bit 2: [name_lo, name_hi) of the name token; name_lo <= name_hi
                    members:           list<MemberUnit>      strictly ascending by (lo, hi, key)
                    barriers:          list<MemberBarrier>   strictly ascending by (lo, hi, kind)
                    has_skipped_group: bool            true iff a skipped conditional group lies at member level
                    in_included_root:  bool            true iff the enclosing root opening under `from` is in an includer file
                    unkeyed:           list<UnkeyedUnit>     strictly ascending by (lo, hi, name, cause)
                    unnamed:           list<UnnamedUnit>     iff flags bit 3: non-empty; strictly ascending by (lo, hi, key, scope)
                    macro_placements:  list<MemberPlacement> iff flags bit 4: non-empty; strictly ascending by (lo, hi)

MemberUnit    := lo: uv, hi: uv, key: digest           body_lo <= lo < hi <= body_hi
UnnamedUnit   := lo: uv, hi: uv, key: digest, flags: u8   body_lo <= lo < hi <= body_hi
                                                          bit 0 `using_directive`; bit 1 `tu_local`; bit 2 `scoped`, only with bit 1; bits 3..7 zero (malformed otherwise)
                 scope: bytes                             iff flags bit 2: a canonical file path, the file that scopes the unit id, written only where it is not this blob's file
UnkeyedUnit   := lo: uv, hi: uv, name: str, cause: str body_lo <= lo < hi <= body_hi; name non-empty
MemberPlacement := lo: uv, hi: uv, flags: u8          body_lo <= lo < hi <= body_hi
                                                      bit 0 `paste_before`; bit 1 `paste_after`; bits 2..7 zero
MemberBarrier := lo: uv, hi: uv, kind: BarrierKind     body_lo <= lo <= hi <= body_hi
BarrierKind   := directive = 1 | include = 2 | macro_expansion = 3 | unrecognised = 4 | skipped_group = 5
               | foreign_opening = 6 | conditional_envelope = 7 | include_envelope = 8 | macro_envelope = 9
```

Offsets must satisfy `open_offset <= body_lo <= body_hi <= close_offset`.
The brace tokens are Kiln's (`NamespaceDef::lbrace`, `rbrace`): `body_lo` is
the end of the `{` token (`Unit::token_end`) and `body_hi` the start of the
`}` token, so a digraph `<%` / `%>` is a brace like any other (WP-300). A
brace that is not a token of this file at the body's bound (written by a
macro) leaves that bound at the body's range as mapped to the file
(`body_lo` at the range's start, `body_hi` at its end), which the fold reads
as macro-written braces (§4.4). No byte of the file is read to find a
brace.

`owned_macro` (WP-175 fix round 9, N3): some of the opening's tokens (its name,
its braces) are written by a macro, and every such token is spelled in an owned
file (an owned `#define BEGIN_NS namespace legacy {`, `09` §9.3 row 1). It is
and-ed over the inclusions with one view. A blob written before the bit reads
`false` (byte `0` or `1`, as the boolean `is_inline` was).

`name` (WP-193 package K2): the file byte range of the opening's name token,
from Kiln's declaration extent (mapped out of a macro expansion to the
invocation), in the opening's file; absent for an unnamed namespace ("no
name"). An opening whose name token the writer cannot place in the opening's
file is not written. Each component of `a::b::c {` is its own opening, with
its own name and the shared extent. Two inclusions that put the name at
different places stay two entries; the fold refuses such a block (§4.4, the
reading guard). A blob written before the field has bit 2 clear.

`unnamed` (WP-232): the keyed units of the opening that are never stayers by
themselves (`09` M6): a namespace-scope using-directive, `static_assert`,
file-scope `asm`, consteval block, and the unnamed object of an anonymous union.
`key` is the unit's `KeyId` (`Keys::content_key_id` for the first four, the
canonical record's object `Keys::key_id` for the last). `tu_local` is
`query::is_tu_local` of the unit; its unit id is then `local_unit_key(key,
file)` with the `file` that `unit_id_of` scopes it by (`model.md` §3.1): `scope`
if there is one, else this blob's file. They differ where a header writes the
unit and another file includes it inside the opening (WP-988,
`spec/landed/migrate/WP-988.md`). A blob written before `scope` has bit 2 clear,
and a reader from before it rejects a row that has the bit.
`using_directive` is Kiln's declaration kind. The units are recorded apart from
`members`: they change no disposition. One `(lo, hi, key)` carries one `flags`
(the extract fails closed, `unit_unknown`, when two readings disagree). Two
entries that differ in `scope` alone are two units.

A unit **stays** iff its text stays: its root is `AllStayers`, or its span lies
in a `StayerRun` of a `Mixed` block that is not refused. A staying unit is
exported: to `StaySetPart.kept` by key, or to `local_kept` by (key, file) when
`tu_local`, with the file that scopes its id.

**Collision (design 232r §5.5).** Two units of one unit id, one staying and
one moving: the fold fails with `FoldError::ContentKeySplit`, naming the unit id
and the file and offset of a staying and of a moving copy (the first of each,
for the smallest colliding id). Verify maps a key to one side, so both cannot be
declared; and a pin or a kept root reaches other roots through the stay fixed
point, where it can change a using-directive's side, and no record lists what
later blocks of its namespace find through it. So the fold settles no
collision, and no colliding id is exported. The fold reads collisions only in a
round with no block refusal (`BlockDecision::refusals`; WP-243): a round with a
block refusal applies nothing, and its sides are provisional (for example, a
unit in a refused span or a refused block reads as moving, although its
refusal's pins keep it in place next round; and a pin reaches other blocks
through the stay fixed point), so the check waits for the first round with no
block refusal, where a collision still fails the fold. A round with a block
refusal computes its collisions by the same logic and records them, without an
error, in `FoldOutput::provisional_collisions` (in id order, each with its
first staying and first moving copy, as the error names them); `slip migrate
survey` reports them (§10). A round the map refuses (any refusal the map writes,
for example `inline_mismatch`, W3 `include_split` for an
opening with no basis decision, or a tier-1 site reason; the fold, running
first, does not see them) is still read,
which fails closed: its collision is an error although the round is never
applied (review 243 SF-1, a known limit). The full fix is for whoever applies
an accepted round to raise the error from the fold's collision data, and the
provisional collisions are a step toward that. Refusing the minimum is design
work (232r CS-1). `BlockRefusalKind` 6 (`content_key_split` of WP-232's fix rounds 1
and 2) is reserved: a reader rejects a part that holds it as malformed. No name is matched; a unit with no key stays out. A blob written
before the field has bit 3 clear.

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
  `from` root itself finds the same entity from anywhere). A use whose Kiln row has a lookup-route set (`spec/ast.md` §18.16: an unqualified call, an operator, a literal operator, a token-less selection) is **not** tied here: its hold row (kind 7) names the keyless unit as `found: pinned`, and the fold keeps one bringer or the holder with it. WJ2 ties the holders of the other uses (names that are not functions, relatively qualified names) as before, and, for a use found through using-directives, the unit of every directive of its path under `from` (WP-245); a use whose path is `FailClosed` names no directive to tie and fails the extract closed (`unit_unknown`). A closure type, which is no unit, is held by the declaration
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
  using-enum) through which the name was found; **every** using-directive on
  the path ordinary lookup took (Kiln's `udir_path`, `spec/ast.md` §18.16.4;
  WP-245, not only its innermost link). A reference that no declaration holds
  (an opening's own text, such as an explicit instantiation of a function) is
  an `UnkeyedUnit` entry at the innermost member span holding its location.
- **WJ3 (WP-304):** read Kiln's `friend_binding` for each friend of a
  class under `from`, including substituted rows. An unqualified friend
  binds the class's unit to the recorded entity's unit, if a declaration of
  that unit is under `from`, in an owned or a read-only file. Any other unit
  never moves, so it has no side to share, and the friend adds no edge
  ([WP-791](landed/migrate/WP-791.md)). If the friend introduces
  an entity, the class's text is a declaration of that entity, and the edge
  is written at the friend line itself; an ordinary namespace-scope
  redeclaration in the same observer gives the same edge
  ([WP-740](landed/migrate/WP-740.md)). A pattern with Kiln's
  `DeferredToInstantiation` status (WP-4560) adds no binding edge. Its
  instance rows carry the bindings, and the fold unions their edges across
  observers. An unresolved friend with neither a dependent `FriendForm`
  nor a dependent friend type refuses with `unit_unknown`.
  A qualified friend is an ordinary reference.
  A hidden declaration written by the class still contributes its member
  span there. A friend definition whose recorded extent lies inside its
  lexical class's body shares that class's disposition through a physical
  link, counted apart from S7.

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
- reach through a using-directive is credited to **every** directive on the
  use's path (Kiln's `udir_path`, `spec_udir_path` for a per-specialisation
  row; `spec/ast.md` §18.16.4; WP-245), a namespace-name referent included
  (its unit is unkeyed, so it sets `reached_unkeyed`); a row whose path is
  `FailClosed` (a path exists but Kiln could not verify it) credits nothing,
  and fails the extract closed (`lookup_unknown`) only when the unit writes a
  using-directive under `from` (the fact's `udir_decls` is non-empty): with
  none, no fact is written and nothing reads the reach;
- the `directives` fact (kind 21) **must** carry `reached_unkeyed`, set
  when any unit reached through the directive has no unit key, and
  `before_unkeyed`, set when a direct member of the nominated namespace
  declared before the directive has none. `before_nested_unkeyed` records
  the corresponding fact for earlier members strictly below the nominee.
  The bounded samples list keys only.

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
  movers' view declared before the directive. WP-320 also accepts an
  earlier nested stayer from that observer's nested-member sample, or its
  `before_nested_unkeyed` flag, as evidence of the old view. Kiln's
  declarations and translation-unit order supply the sample. For a
  namespace-scope directive reaching only movers, WP-319's two refusal
  cases require this evidence in the observer that needs it. A pair may
  depend on the existence of a nested stayer, or a nested mover may be
  reached without any recorded prior direct member. The nested sample has
  its own eight-key cap. A truncated sample without a recorded stayer
  supplies no opening witness and fails closed. WP-255: before refusing,
  U1 reads Kiln's witnesses of the directive (kind 21 `witnesses`, Kiln
  `spec/ast.md` §18.16.7). When the movers' view precedes the directive
  (a moving direct member of the nominee is declared before it, or, WP-266,
  a moving member below the nominee is, with no stayer below it in the
  nested sample and that sample whole or no stayer declared below the
  nominee corpus-wide: the mover's opening of the nominee precedes the
  directive) and, in every observer, Kiln's list is exact and every declaration it
  found through the directive is on the movers' side under the converged
  stay set (a key that moves; a namespace with a mover and no stayer in
  it or below it), the directive is retargeted: every lookup through it
  used the movers' part, and the image directive names that part. WP-269:
  each observer is one command, so a nested opening in a conditional arm
  that some command does not take gives that observer no view, and a
  nested opening after the directive gives none (the nested sample is cut
  at the directive in Kiln's translation-unit order). An unkeyed witness is
  never shown to move. Otherwise the per-file decision is
  `refuse_visibility` (code 3), with the reached moving units and the
  moving keys of the exact witnesses as subjects: a list Kiln cannot give
  exactly (`unknown`) refuses as before, and a stayer found through the
  directive (an unselected candidate included) keeps it from naming the
  movers' part alone. The witness list does not show which openings
  precede the directive, so the nested sample still decides whether the
  old directive can stay (`pair`, `pair_guarded`). P0 records
  `directive_visibility_unknown` at the directive and pins those units.
  A retargeted directive whose translation unit also declares a stayers'
  part of the nominee names only the movers' part: verify reports it
  (`(the part the rule moves)`), and the publication gate reads its
  post-image witnesses as below. WP-266: a stayers' part declared after
  the directive is read from kind 21's later members (`after_sample`,
  `has_more_after`, `after_unkeyed`: the members in or below the nominee
  that Kiln declares after the directive in translation-unit order). When
  some observer's later member stays or has no key, or its sample is
  truncated and a stayer is declared in or below the nominee
  corpus-wide, a directive that reaches a mover is not retargeted, by
  either rule above: the decision is `refuse_visibility`, with the same
  subjects. A directive that reaches nothing is still retargeted, and the
  gate reads it. An empty opening of the old root before the directive
  (a Kiln-certified stub, requested from Kiln) would let such a directive
  keep the old nomination as a pair.

The U1 basis decision marks a pair shared when more than one survey
reading contributes at the directive's physical offset. Identical fact
blobs still count all contributing observers. Per-file basis extension 21
encodes the marker in bit 3 of the decision code, only for `pair` and
`pair_guarded`. When a shared pair cannot be written in one reading, a
written tier-0 nomination vetoes a different reader's retarget over the
same text. A macro-spelled nomination or an unwritable sole reading takes
the per-use fallback.

For a single-component root, P0 may replace the pair with a new-only
nomination when Kiln's projected lookup certifies that both the written and
canonical old paths are absent at the directive. Kiln must also certify
that every opening and segment of the original nominee moves, including
later openings, and that the new spelling names exactly that namespace.
A visible old nominee keeps the pair. An available projection that fails
to certify either case refuses the edit and pins the pair's subjects.
When Kiln cannot form the projection, the ordinary paired decision
applies. Kiln WP-5219 tracks semantic reopenings and exact-site answers
before a disjoint refusing opening.

The U3 decision is per-file basis extension 24: the aliases of the file at
the movers' view, `list<{ lo: uv, subjects: list<{ unit: digest, name: str }> }>`,
strictly ascending by `lo`. An alias that is not listed keeps its text, except
where its target as written no longer finds the namespace (WP-1036, below). A
listed one denotes the movers' view in the rows' walks: its target is a site
like any other name, spelled toward the namespace it names, and a use through
it whose referent moves is not touched. An entry's subject is the least
moving unit reached through the alias, else the least one declared in its
target or below. Staying that unit turns the decision to the stayers' view, so
a judged image that refutes the target's edit has something to withdraw. The
fold does not ask whether the view is declared before the alias: where it is
not, that reader's image does not parse, and the subject stays. Two
re-declarations in different files are decided apart, and a pair that
disagrees is refuted in the same way. An alias at block scope is at the
movers' view only if no part of its target stays. Its target is in its
function's digest, which `verify.md` §4 step 5 R1 does not clear, and that
target is another one where a dependency opens the new namespace too. Kept,
the alias is the same, and each use that moves is written in full.

**The target of an alias that is not listed (WP-1036).** It is written by the
rule for the target of a block using-directive
(`spec/landed/migrate/WP-343.md`, "A kept directive's target whose lookup
moves"), at any scope: where the walk of the target meets a namespace under
the root that the image does not declare on the walk's side, the target is
spelled toward the one side that declares its nominee. `namespace V = vend;`
in a block that moves becomes `namespace V = ::legacy::vend;` when
`legacy::vend` stays, and in a function that stays `namespace V = inst;`
becomes `namespace V = ::acme::proj::inst;` when `legacy::proj::inst` moves. The
alias then denotes that side in the walks of the names through it, so those
names and an alias of the alias keep their text. A nominee that both sides
declare, or neither, is not written: `alias_dead`. A target that is itself an
alias, and that the walk no longer finds, is spelled toward the namespace that
holds that alias, and keeps its name: `namespace V = L;` becomes
`namespace V = ::legacy::L;`. The alias then denotes what `L` does. A target
whose every component is found on its side keeps its text. The facts are Kiln's
`ns-alias` row of the target and the routes of its components.

One line can name two namespaces: `namespace L = in;` in a file that is
included in `legacy` and in `legacy::sub`, each with an `in`. No spelling is
right for both readers. Per-file basis extension 43 is the aliases whose
readers recorded two targets, with the re-declarations of each in the file,
`list<uv>` of their `lo`, strictly ascending and never empty; each reader keeps
the text of such an alias. A reader that names a namespace outside the root
records no target, so it is not counted here: the image's check refuses a
spelling that is wrong for it.

Decided from the reached keys alone, U3 is wrong in three shapes, each with
a `_dep` variant where a dependency declares `acme::in::rf` and the post
image compiles and calls it:
`namespace L = ::legacy::in;` reaching the keyless `rf` and a moving `P`
would be retargeted to `::acme::in`, and `L::rf(0)` would name nothing; so
would a file-scope `namespace GL = legacy::in;` used as `GL::rf(0)` and
`GL::P{}`; and so would `L` in `namespace L2 = L;` when `L2::rf(0)` is the
only use of `rf` and `L::P{}` is `L`'s own.

The extract fails closed (`unit_unknown`) when such a tie cannot be
recorded: a qualifying namespace alias is held by no declaration; a keyed
partner is written outside every opening (its text stays while its name
would move); or a content-keyed partner in an owned file, or a reference in
an opening's own text, is at no member span. The extract fails closed
(`lookup_unknown`) under the six rules of kind 7's "Extraction" (including
an ADL bringer such as a closure type that no declaration holds). The N-3
over-refusal is gone: a use found both through a using-directive and by ADL
has both routes.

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

Records edges from explicit or partial specialisations, explicit
instantiations and written deduction guides to their primary template
(and any intermediate partial specialisation). WJ3 writes a friend edge
`dependent = entity, primary = class` to the file of the friend declaration.
MF-H1 writes one edge `dependent = entity, primary = writer` for each block-scope
`extern` variable or function declaration of an entity under `from`, in every
translation unit that has one, whatever the declaration order (`writer` as in
kind 3; written to the file of the block declaration). The fixed point gives
each pair one disposition across translation units. So a function whose body
declares `int g();` stays when `g` stays, when `g` is defined in a file that may
not be edited, or when `g` is used and defined in no file of the run (S2, section
4.3): moved alone, it would name another function and the program would not link.
The tie guard (§4.3) checks both ends:

```
PrimariesFact := links: list<PrimaryLink>   non-empty; strictly ascending by (dependent, primary)
PrimaryLink   := dependent: digest
                 primary:   digest          dependent != primary
```

Kind 34 (`FACT_KIND_PHYSICAL_FRIENDS`) uses the same payload for the subset of
kind 4 edges in that file's blob backed by a friend definition inside its
lexical class. The fold carries these edges in the same worklist and reports
`PhysicalFriend` when the edge adds a stay. The kind 4 row lets older folds keep
the same pair together. A reader that predates stay reason code 9 refuses a
basis using that reason.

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

Use the individual resident candidates of [verify §2.1](verify.md) for
every owned declaration under the destination (WP-532). Record the digest
and kind of its determinate pre-image key. This includes an implicit
declaration with its own key and a declaration keyed by content. For
example, a using-declaration and each shadow that it introduces are
separate candidates. Record a local key in each file that declares it.
A change to its content or target must still pass the usual comparison.

Only a non-namespace entity keyed directly under a namespace can have
an individual entry. Members keyed under a class and specializations
keyed under a template follow that owner. An entity made entirely by
instantiation follows the instantiating class as specified in verify
§2.1. No opening is listed as a whole by this fact.

#### Kind 6 — `used_declared_only` (`FACT_KIND_USED_DECLARED_ONLY`)

Legacy record of declared-only class member uses. Existing observers may
provide this row. New extraction writes kind 37.

```
UsedDeclaredOnlyFact := incomplete: bool
                        used:       list<digest>  strictly ascending member keys
```

At least one of `used` must be non-empty or `incomplete == true`. An
incomplete legacy record holds the declared-only members seen by observers
that reference its blob.

#### Kind 37 — `odr_uses` (`FACT_KIND_ODR_USES`, WP-429)

One row accompanies a kind 2 row with declared-only entities. Its lists
are strictly ascending by key and may be empty. `used` and `unknown` are
disjoint and refer to declarations in that kind 2 row. `class_allocation`
(WP-780) holds keys of `used`.

```
OdrUsesFact := used:             list<OdrUsed>
               unknown:          list<digest>
               class_allocation: list<digest>
OdrUsed     := key:     digest
               name:    str
```

Kiln's `Ast::odr_use` reports the per-entity state for the whole observer.
`Used` includes implicit uses. Its display name is used in the T2 report.
`Unknown` supplies conservative evidence.

A key is in `class_allocation` if the evidence of every declaration with that
key in the observer is `Used` with the one kind `ClassAllocation`: the
definition of a constructor or destructor uses the class's allocation or
deallocation function, and nothing else does. A row written before WP-780
ends before this list and does not decode (`Truncated`), and a reader from
before finds bytes after its end (`Malformed`). Neither is read as the other.
A key in neither list has Kiln's `NotUsed` answer. Synthetic vtable
declarations continue to use Kiln's emission verdict and take the
conservative arm when the vtable is emitted elsewhere.

#### Kind 7 — `lookup_holds` (`FACT_KIND_LOOKUP_HOLDS`, WP-226, F1-ADL §3.2)

Records σ-free lookup-retention constraints for calls that cannot be respelled
(operators, user-defined literal suffixes, `co_await`, implicit lookups,
per-specialisation and dependent calls, read-only or macro-body calls, keyless
or hidden-friend targets, and named ADL-only calls). Each row is a
**disjunction** over the routes by which lookup found the selected function:
after the split, at least one route must remain alive under `σ`.

```
LookupHoldsFact := rows: list<HoldRow>     non-empty; strictly ascending by (routes, holder)

HoldRow         := class:  HoldClass       uv, 1..=6
                   site:   uv              file byte offset of the token or construct (reports only)
                   holder: opt<UnitRef>    u8 (0 = absent, 1 = present) + UnitRef iff 1;
                                           present iff at least one route is `ord_ns` or `ord_udir`
                   routes: list<HoldRoute> non-empty; strictly ascending by (kind, found)

HoldRoute       := found: UnitRef          unit of the declaration lookup found (shadow if any)
                   kind:  RouteKind

RouteKind       := adl_ns   = 1, bringers: list<UnitRef>   non-empty; strictly ascending
                 | ord_ns   = 2
                 | ord_udir = 4, directives: list<UnitRef>   non-empty; strictly ascending
                                           (tag 3, one `directive`, retired by WP-245)

UnitRef         := keyed    = 1, key: digest               raw KeyId (program-wide) or local_unit_key (TU-local)
                 | pinned   = 2                            keyless unit under `from` (always stays: σ = S)
                 | fixed    = 3                            declaration outside `from` (never moves: σ = S)

HoldClass       := h_op     = 1 | h_imp   = 2 | h_dep   = 3
                 | h_ro     = 4 | h_ent   = 5 | h_named = 6
                 | h_reach  = 7                            forward-only (WP-407)
```

Total orders used for canonical sorting and validation:

- `UnitRef`: `keyed(k1) < keyed(k2)` by unsigned 32-byte lexicographic digest
  order, and `keyed(_) < pinned < fixed` (matching wire tags `1 < 2 < 3`).
- `opt<UnitRef>` (`holder`): absent (`None`, wire byte `0`) `<` present
  (`Some(u)`, wire byte `1`, ordered by `UnitRef`).
- `RouteKind`: `adl_ns` (tag `1`) `< ord_ns` (tag `2`) `< ord_udir` (tag `4`).
  Within `adl_ns`, `bringers` lists compare lexicographically element-by-element
  under `UnitRef` order (shorter prefix first). Within `ord_udir`, `directives`
  lists compare the same way.
- `HoldRoute`: ordered by `(kind, found)` (so all `adl_ns` routes precede
  `ord_ns` routes, which precede `ord_udir` routes).
- `HoldClass`: ordered by wire code `h_op (1) < h_imp (2) < h_dep (3) < h_ro (4)
  < h_ent (5) < h_named (6) < h_reach (7)`. The potential reach of a non-member
  function (`h_reach`) is forward-only (`spec/landed/migrate/WP-407.md`).

Per-blob deduplication precedence (`LookupHoldsFact::from_rows`): within a
single blob, rows sharing `(routes, holder)` (after sorting and deduplicating
each route's `bringers` and each row's `routes`) collapse to one row keeping
the **least `(class, site)`** — least `HoldClass` wire code first (so mandatory
hold classes `h_op..=h_ent` take precedence over optional `h_named`), then
least `site` byte offset. The resulting `rows` list is sorted strictly
ascending by `(routes, holder)` (comparing `routes` lexicographically under
`HoldRoute` order, then `holder` under `opt<UnitRef>` order).

Invariants checked by `LookupHoldsFact::from_bytes` and `LookupHoldsFact::validate`:

- `rows` is non-empty and strictly ascending by `(routes, holder)` (enforcing
  per-blob deduplication by `(routes, holder)`).
- Every `HoldRow` has a non-empty `routes` list strictly ascending by
  `(kind, found)` (so `adl_ns` routes precede `ord_ns` and `ord_udir` routes).
- Every `adl_ns` route has a non-empty, strictly ascending `bringers` list, and
  every `ord_udir` route a non-empty, strictly ascending `directives` list.
- `holder` is present (`Some`) iff at least one route in `routes` is `ord_ns`
  or `ord_udir`; an ADL-only row carries `holder = None`.
- Wire tags outside the listed values (`HoldClass` `1..=6`, `UnitRef` `1..=3`,
  `RouteKind` `1`, `2`, `4`, `holder` flag `0..=1`) fail decoding with `Malformed`;
  the retired tag `3` is one of them.

**Extraction (WP-P1, design 227r).** The extract writes kind 7 from Kiln's written-reference tables only: entries, per-specialisation rows (`specs()`), substitution rows and token-less selections, each with its route set (`routes`, `spec_routes`, `subst_routes`, `token_less_routes`; `spec/ast.md` §18.16) and its ADL set's bringers. It performs no lookup and reads no definition-context found set.
The ordinary type and value routes supplied by WP-4536 stay with P0's written-name walk. The kind-7 eligibility check reads the selected declaration kind.

**Written-reference holders (WP-484).** For every role, relocation resolves
each holder through one canonical accessor (`relocate::holder`) that calls
Kiln's `WrittenRefs::text_owner` (Kiln `spec/ast.md` §18.3.2) and projects real
parameters to their declaring function or template before asking which
declaration owns the text or which unit moves it. This applies to `enclosing`,
every member of a holder group, token-less holders, and the owner of a closure.
A nested function-prototype parameter's lexical `ctx` may be a namespace or a
class. Kiln's link gives the writing declaration, including a template pattern
when the prototype occurs in a default argument. Slip uses that single accessor
for holds, ties, surveys, requalification, and linkage attribution (including
direct function parameters as well as nested prototypes); raw `enclosing` and
holder-group reads stay inside that module. Directive, using-declaration,
namespace-alias, and friend-declarator identities come from dedicated
role-checked accessors in the same module.

Real function parameters and template parameters retain their own IDs under
`text_owner`. The accessor projects them to their declaring function or
template (leaving an unattached parameter, such as an explicit instantiation
declarator's parameter, as unattached for callers that need its lexical scope)
without inferring a prototype owner from context. The existing rules for
missing endpoints apply.

- *Rows.* A row whose route set is complete and non-empty gets a hold unless it is a named call in editable text outside a macro body, `how` `Unqualified` or `Both`, no route through an explicit block-scope using-directive under `from` to a `found` in editable text (WP-346), every route's `found` a declaration of the entity itself (otherwise failing closed with `lookup_unknown`), and the entity a keyed fold unit under `from` (`09` R2–R6a and R9 decide it). A `c_linkage`-keyed entity under `from` that is not owned has no fold entity (and no requalifier currently rewrites calls to it), so `uref` treats it as `pinned` and the row is classified `h_ent` (fail closed; narrowed back when the requalification engine handles `c_linkage` rows). Classes: `h_op` (role `Operator`, `UdSuffix`), `h_imp` (token-less), `h_ro` (read-only text or a macro body), `h_ent` (a route found a using-shadow, or the entity is keyless, a hidden friend, an unowned `c_linkage` entity, or outside `from`, or a named call's route passes through a block-scope using-directive under `from` to a `found` in editable text), `h_dep` (a per-specialisation or substitution row found by `Adl` alone), `h_named` (an entry found by `Adl` alone); the first that applies.
- *Units.* `found` is the unit of the declaration lookup returned (a using-shadow's using-declaration); bringers are `AdlSet::bringers(ns)`; the holder is the entry's (`holders`, `enclosing`), the pattern entry's for a per-specialisation or substitution row, and the token-less row's `holder`. A declaration outside `from` is `fixed`, a keyless unit or an unowned declaration under `from` with no fold entity (a dependency `c_linkage` entity, using-declaration, or namespace alias) is `pinned`, a content-keyed holder `pinned` with an `unkeyed` entry at the site (when the row has an `adl_ns` route its ordinary routes are dropped instead and it has no holder). An explicit namespace-scope using-directive under `from` is content-keyed and recorded `pinned` with an `unkeyed` entry at its span (dropping its ordinary route when an `adl_ns` route is present); an implicit using-directive of an unnamed namespace (`DeclFlags::IMPLICIT`) has no separate declaration and is translated as `ord_ns`.
- *Routes.* `AdlFriend` and a block-scope `Ordinary` route are always alive. `AdlNamespace { ns }` is `adl_ns(found, bringers)`. `Ordinary { scope, udir }` is `ord_ns(found, holder)` or `ord_udir(found, directives, holder)`, `directives` the units of **every** directive on the route's using-directive path (`route_udirs`, Kiln `spec/ast.md` §18.16.4; WP-245: a path of more than one directive no longer fails closed), deduplicated and ascending; when `found` is `fixed` it is always alive iff `scope` is the translation unit or a namespace whose path is `to` or a proper prefix of it, and with directives it is then `ord_ns(directive, holder)` when the path has exactly one directive (counted **before** deduplication: two directives of one unit give `ord_udir(d, {d}, holder)`), else `ord_udir(d, directives, holder)` with `d` the least directive unit standing in for `found`. A route whose units are all constant (`fixed`, `pinned`) or all one unit is always alive, as is an `adl_ns` route whose `found` is one of its bringers. A row with an always-alive route is not written.
- *Fail closed* (`lookup_unknown`): (1) a route set that is not complete; (2) `how` `Adl` or `Both` with no route set; (3) a call (an ADL set is recorded) not found as a member or by a qualified name, with no route set; (4) an `Operator` or `UdSuffix` row selecting a non-member function, not qualified, with no route set; (5) a token-less row needing a holder that Kiln does not give; (6) an associated namespace with no bringer, or a bringer, found declaration or directive that no declaration holds; (7) a non-shadow route `found` that is not a declaration of the row's `entity`; (8) an argument-dependent lookup whose recorded set Kiln marks as not whole (`FOUND_INCOMPLETE_*`; `… has an argument-dependent lookup that is not whole (<cause>)`), whatever its route set says: a candidate can be missing from the set, so also from the routes. One such set is read as a whole one (WP-905): its only cause is that places were not searched (`not-searched`), Kiln lists them (`AdlSet::unsearched`; a mark with an empty list can mean any place), and the move touches none of them. Another compiler's candidates are the recorded ones and those of the name in the listed places, and the move does not change what an untouched place holds. The move touches a listed place that is (a) a namespace, if it is `outermost_of_inline(N)` of a namespace `N` at or under `from` or `to`; (b) a namespace that is `outermost_of_inline` of the innermost namespace of a namespace-scope using-shadow that ends in a function or function template under `from` or `to`, since `using legacy::f;` becomes `using acme::f;` and also brings what `acme` holds already; (c) a class whose innermost namespace is at or under `from` or `to`; (d) any other declaration. In a closed world (the plan declares it, and no compile of its databases was left out) a touched place counts only if it holds a function of the looked-up name, in the tree of the unit itself (WP-1006, `landed/migrate/WP-1006.md`): for a namespace a function, a function template, or a using-shadow that ends in one, in any namespace of its group, which is the namespace, its inline namespaces, and those of the same path under the other root; for a class a friend function or friend function template. The name is that of the selected entity; for a comparison operator each comparison operator counts, since C++20 looks one up for another. Without an entity the place counts. The place of a definition-time set is not asked for, so such a set stays refused. The same question is asked of the image (`verify.md` §5.2 step 2): the move can give a call an associated namespace, and so an unsearched place, that it did not have. (8) is tested before (1) to (7). As each of the others it is an error of the extraction and stops the whole run: no file is published, also none that has no such lookup (WP-802; to hold the file alone is WP-807). A run that lists its causes makes the plan without the unit and judges the others (WP-1007, `spec/landed/migrate/WP-1007.md`).
- *Boundary.* A template that no observer instantiates (or whose only instantiations select built-ins) has no row; because `slip_digest` digests the pattern's definition-context found set, verify reports `changed` on the template pattern when a declaration in that found set moves away from the staying pattern.

*Version rule (WP-226).* Kind 7 is added under `FACT_BLOB_FORMAT = 1` via
§2.1 rule 7 with no format version bump.

#### Kind 35 — `ordinary_lookup` (`FACT_KIND_ORDINARY_LOOKUP`, WP-316)

For a dependent unqualified id-expression or operator, Kiln's
`found_at_definition` records the declarations visible to ordinary lookup
at the pattern site, including candidates for rewritten operators
(WP-321). `pattern_ord_routes` identifies the route that found each
declaration. For every non-member function with a direct ordinary
route in a namespace under `from`, the extract writes one pair of
canonical namespace units, holder and candidate. A direct route has
the same found declaration and no using-directive path. When it finds a
using-shadow, the candidate unit is the using-declaration Kiln records
as introducing it (`Ast::shadow_using`, WP-319). A missing introducer
refuses as `ordinary_lookup_unknown`. A set can have one candidate. The
producer's ADL flag permits additional candidates at instantiation and
leaves these definition-time candidates in the set. ADL and directive
routes keep their existing rules.

The payload uses `LookupHoldsFact` with class `h_dep`, a holder and exactly
one `ord_ns` route per row. Rows are separate requirements, so every
recorded pair must stay on one side. An unavailable route record or
canonical endpoint for an applicable candidate fails closed as
`ordinary_lookup_unknown`. Operators and id-expressions use the same
canonical holder rule as kind 7, including in function prototypes.
The extract reads Kiln's facts without performing lookup or comparing
names. The fold checks the units and enforces the pairs in S6 (§4.3).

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
- `openings` (fix round 3): an owned opening of `rule.from` at which this
  translation unit saw `forbids_tail` (a multi-component tail the opening
  cannot take) or `macro_depth` (a `--to` component that is an object-like
  macro in effect at the opening). **From WP-193 package K1 the extractor
  writes no `openings`**: a tail of more than one component is refused at the
  rule (`to_tail`, §4.6), and a `--to` component that is the name of any
  macro definition is an `ambiguous` row. The format keeps the list (and the
  fold its checks) for a reader of older blobs.

From WP-193 package K1 (the design revisit of 2026-11-30, §3) the rows are
two predicates, each read from Kiln's records; neither runs lookup in an
imagined program, reads macro state at a location or reads bytes:

- **(a) `namespace` / `inline_namespace` / `not_namespace`: each prefix
  `rule.to[..depth]` resolves to exactly that namespace or to nothing**, in
  Kiln's namespace tables, walked from the translation unit one component at
  a time (`lookup_local` in the parent). When the table holds one namespace
  declared in the parent itself and nothing else, every declaration of it is a
  `namespace` row, or `inline_namespace` when the entity is inline (Kiln's
  entity flag). Any other entry is a `not_namespace` row (the fold refuses the
  rule, `to_not_namespace`), its `what` naming it: a class, typedef, function,
  variable, enumerator, namespace alias or using-declaration (`what` from its
  kind; a hidden friend's is prefixed `friend`), a `second namespace`, or a
  `namespace reached through an inline namespace`. The walk stops at the first
  prefix that resolves to nothing or is refused.
- **(b) `ambiguous`: anything else bearing a component the rename writes.**
  The components the rename writes are `rule.to[k-1]` for `k` past the parent
  of `rule.from` (the shared parent prefix is not written). A row is recorded
  at `depth = k` for every declaration of any kind and in any scope (a class
  member, a local, a friend, a block-scope name, an enumerator, an anonymous
  union's member included) named `rule.to[k-1]`, except a declaration of the
  namespace `rule.to[..k]` itself as (a) resolved it; for every dependent name
  Kiln's AST records with that name (an unresolved lookup such as `acme(t)`
  or `acme<int>(t)`, a member of a dependent object, a name in a dependent
  scope; `what` is `dependent name`); and for every macro definition of that
  name in the preprocessing record, by membership, with no liveness window
  (`what` is `macro`, at its `#`). A record that cannot list every definition
  (a restored or imported record, a record whose scope is not full) gives one
  row at the start of the main file whose `what` names cause
  `kiln/macro-state`.

The cost is over-refusal when a written `--to` component's name is used for
anything else in a translation unit, which for a fresh root name is nothing.
The fix-round-2-to-6 rows (lookup modelled over string paths: inline and
unnamed namespaces, using-directives, argument-dependent lookup, block-scope
declarations, translation-unit order and macros live at an opening) are
replaced; their tests are kept, re-blessed to these predicates' refusals.

The fold (§4.6) reads every observer's rows; the map reads the folded root
extension 32 (§5.1).

#### Kind 33 — `reading` (`FACT_KIND_READING`, WP-193 packages K2 and K3)

How one observer reads an owned file, reading by reading. Written for
**every owned file the observer reads or probes** (enters, imports, embeds,
or names in a `__has_include` / `__has_embed` query), whether or not it has
another fact, so a blob may hold this row alone. Its absence is not "did not
read the file": the fold's completeness check (§4.4) fails `MissingReading`
instead.

```
ReadingFact  := version:     u8 0, uv 2          the K2 payload (no version) is rejected
                paths:       list<list<bytes>>   strictly ascending; OpeningRole.path indexes it
                probed_only: bool                1 iff instances is empty
                instances:   list<ReadInstance>  in entry order
ReadInstance := opaque:    u8                    0 or 1; when 1 the two lists are empty
                skipped:   list<(lo, hi)>        ascending, disjoint, each lo < hi
                roles:     list<OpeningRole>     ascending (not strictly)
OpeningRole  := open:      uv                    the offset blocks are keyed by
                component: (index, count)        index < count
                path:      uv                    index into paths
                name:      opt (lo, hi)          lo <= hi
                flags:     u8                    bit 0 spelled, bit 1 inline,
                                                 bit 2 in_included_root, bit 3 under_from
                complete:  u8                    0, or why the row wrote no block row
```

- One instance per reading: the main file, and each `Entered`, `Imported` or
  `Embedded` row of Kiln's preprocessing record that names the file, in entry
  order.
- `skipped`: the groups the reading skips, from the end of a not-taken or
  not-evaluated conditional directive's line to the `#` of the next directive
  of its conditional, or to the end of the inclusion when unterminated (Kiln's
  `PpRecord::group`; ledger row 48).
- `roles` (WP-193 K3, design revisit of 2026-12-01 §3.1): one row per
  namespace declaration (each component of `namespace a::b {` has its own)
  whose first token lies in this reading, of any namespace, written by the
  members writer in the same pass as kind 3, the declarations it declines
  included. `open` is its `open_offset` (kind 3); `component` its place in a
  nested-name definition; `path` its absolute path, inline and unnamed
  namespaces included; `name` the name token's range in this reading
  (absent: unnamed, or not in this reading); `spelled` the name token is
  written in the file here (its `Loc` is not a macro location); `inline` the
  entity's flag; `in_included_root` and `under_from` as in kind 3.
  `complete` is 0 when the row wrote its block row (or is an outer component
  of one that did), else the reason: `name_elsewhere = 1`, `brace_elsewhere =
  2`, `spans_inclusions = 3` (the definition's two ends in different readings:
  `BEGIN_NS` / `END_NS` headers), `linkage_block = 4`, `whole_macro_nested =
  5`, `bounds = 6`, `no_path = 7`, `offset_shared = 8` (another declaration at
  the offset, not a component of it, wrote the block row).
- `probed_only`: the record names the file in a query row only, and the unit
  has no unattributed (`Embedded`) row. No reading lexes it. Kiln names the
  file in a `__has_include` query row and in no `__has_embed` one, so a file
  only `__has_embed` probes is not `probed_only`: its reading is opaque and
  its blocks refuse `include_split` (an over-refusal; WP-193 re-check l
  finding 3, a Kiln request for `Query.file` on `__has_embed`).
- **Opaque** (fail closed): an `Imported` or `Embedded` reading; any reading
  of a unit whose record has a gap (`RESTORED`, `IMPORTED`, a truncated or
  structure-only record) or a skipped group it cannot place; an instance whose
  skipped groups overlap; an owned input with no row in the record that is
  not `probed_only`. An `Embedded` row names no file (ledger row 47), so a
  unit with one gives every owned file it reads one more opaque instance.

Encoding: `u8 0`, `uv 2`, the path table (`count`, each path a `count` of
`bytes`), `bool probed_only`, `count` instances; per instance `u8 opaque`,
`count` skipped groups each as `uv (lo - previous hi)`, `uv (hi - lo)`, then
`count` roles, each `uv (open - previous open)` (the first from 0), `uv
index`, `uv count`, `uv path`, `u8` name tag (0 none, 1 then `uv lo`, `uv
(hi - lo)`), `u8 flags`, `u8 complete`. The writer reads no byte of the
file: everything comes from Kiln's records (`slip_kiln::readings`, the
declaration extents, `NsCache` paths).

#### Kind 41 — `symbols` (`FACT_KIND_SYMBOLS`, WP-713)

One of the two rows of the blob that section 57 of a shard names (`model.md`
§8), beside kind 42; it is in no `facts` section. The front end's linkage names of the
functions, variables and classes of one parse, by the keys of the digest
walk of that parse.

```
Symbols   := rows: list<SymbolRow>          strictly ascending by (key, role, symbol)
SymbolRow := key:    digest
             role:   u8
             symbol: bytes                  not empty
```

| role | |
|---|---|
| 0 | declaration: of a function that is no constructor or destructor, or of a variable |
| 1, 2, 3 | the complete, the base and the deleting variant of a constructor or destructor (deleting: of a destructor only) |
| 4 | the comdat that the variants share |
| 5 | vtable of a class with virtual functions or virtual bases |
| 6 | VTT of a class with virtual bases |
| 7, 8 | `type_info` and its name, of a class |

Another role is malformed. A symbol is a proposal for the name that the
compiler writes at the command's clang level, and nothing corrects it: what
is not in the compiler's text joins nothing there. A row does not say that
the unit defines the entity, only that it can name it. An entity without a
row has none for one of the reasons that the counters `digest.symbols.*`
give:

| counter | the entity has no row because |
|---|---|
| `unkeyed`, `indeterminate` | the walk formed no key for it, or an indeterminate one |
| `static_local` | a static local has no key |
| `numbered` | its name has a number that the front end gives in the order in which it writes the names, so here it could be another entity's |
| `unnamed` | the front end cannot write its name |
| `reason.<reason>` | the front end's list has this reason and no name, and for g++ nothing is proposed instead (`spec/landed/migrate/WP-852.md`). Counted only where a rule touches the name, and also for a role of a class, whose name is a proposal all the same |
| `panicked` | the front end stopped while it made the name |
| `untouched` | it has a name that no rule touches; see below |

Two counters are of no entity without a row: `given_objects` counts the declarations
with an assembler name that are of no function (and those that can have one that the
front end does not record), and `given_texts` the `asm` whose text has `_ZTS`. Either
one turns off the rule of `spec/landed/migrate/WP-915.md`.

`rows` counts the rows that every parse writes. The names that no rule
touches are about a hundred times as many, and are the same in the source
and in the image. A name has its row when one of these holds:

1. A declaration that the front end spelled the name from lies in a namespace
   that a rule from the source to its image, or back, matches. The front end
   lists these declarations while it makes the name: scopes, types of
   parameters, the result of a template, arguments of templates, the class of
   a pointer to member, and the types it searched for tags of the ABI. So the
   name of a function that stays has its row when a type in it moves. A name
   for which the front end gives no such list, or an incomplete one, has its
   row, and so has every name when a rule names no namespace.
2. The source gives the name (`asm`). It can be the one that an entity gets
   by its move.

An entity whose row is missing has an unknown name, not an unchanged one:
what rests on it is refused. An entity that has no symbol (a template, a deleted
or immediate function, an invalid declaration) is not counted. The absence
of the section says that nothing is known of the symbols of the parse,
never that none changed.

#### Kind 42 — `owners` (`FACT_KIND_OWNERS`, WP-863)

The other row of that blob. It says of which namespace-scope unit a symbol is,
where kind 41 does not say it. It chooses only what stays after a refusal
(`spec/landed/migrate/WP-863.md` §1): nothing is paired or accepted by it.

```
Owners      := members: list<MemberOwner>   strictly ascending by (key, unit)
               symbols: list<SymbolOwner>   strictly ascending by (symbol, unit)
MemberOwner := key:     digest              as in a row of kind 41
               unit:    digest              the unit's id, as the fold has it
SymbolOwner := symbol:  bytes               not empty; in no row of kind 41
               unit:    digest
```

An entity that is its own unit has no `MemberOwner`. The two lists can be empty,
and the row is there all the same.

#### Kind 36 — `macro_openings` (`FACT_KIND_MACRO_OPENINGS`, WP-426)

Each row records a Kiln fate for a token in the blob's file. A delivery is
an opening only when Kiln associates that exact location with the name of
a `NamespaceDef` for the migration root. A read-only definition or a
macro-brace observation is recorded at the opening in the invocation file.

```
MacroOpeningUses := uses: list<MacroOpeningUse>
MacroOpeningUse  := lo: uv  hi: uv  fate: u8  root?: MacroOpeningRoot
MacroOpeningRoot := file: bytes  offset: uv
```

The range is non-empty (`lo < hi`). Tag 0 carries `root`, with a canonical
file path and the opening offset. Other tags carry no fields. The tags are
0 root delivery, 1 other role, 2 paste, 3 stringize, 4 dropped, 5 macro
invocation, 6 directive use, 7 unrecorded, 8 unused, 9 read-only definition,
and 10 macro braces. Rows are strictly ascending by `(lo, hi, fate)` in
this tag order, with root deliveries ordered by `(file, offset)` within
tag 0. Unknown tags and trailing bytes are malformed.

### 2.3 Survey raw fact kinds (`16..=29`)

WP-192 reserves fact kinds `16..=31` and defines kinds `16..=28`. Design 11
defines kind `29`, leaving `30..=31` spare. Every row is a pure raw function of one translation unit, the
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
callee or associated set touches `from`; an operator use whose set is not
known (the walk's `Unknown`, no Kiln set, or Kiln and the walk disagree) sets
`assoc_unknown = 1`. The K6 entries (a TU `k6_tu_refused` held, its sites and the
operators over them) went with WP-218's pin move: Kiln WP-3794 decides a
guide's `explicit(expr)`.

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
`before_sample` and `before_unkeyed` scan direct members declared before
the directive. WP-320 separately samples earlier members strictly below
the nominated namespace. WP-266 samples the members in or below it
declared after the directive (`after_sample`). Each sample contains the first eight distinct
keys in Kiln's translation-unit order, encoded in ascending key order.
The separate samples preserve the existing direct mover evidence. The
unkeyed flags cover earlier declarations outside the bounded key samples
as specified in §2.2.

```
DirectivesFact := entries: list<DirectiveEntry>,  non-empty; strictly ascending by (file_offset, unit_pos)
                  before_nested: DirectiveBeforeNested[entries.len()]  one per entry in order
                  witnesses: DirectiveWitnessRecord[entries.len()]  one per entry in order
                  after: DirectiveAfterMembers[entries.len()]  one per entry in order
DirectiveEntry := file_offset: uv, unit_pos: uv, scope: DirectiveScope,
                  nominated: list<bytes>, reached: list<digest>,
                  reached_unkeyed: bool,
                  before_sample: list<digest> (<= 8), has_more_before: bool,
                  before_unkeyed: bool
DirectiveBeforeNested := before_nested_sample: list<digest> (<= 8),
                         has_more_before_nested: bool, before_nested_unkeyed: bool
DirectiveAfterMembers := after_sample: list<digest> (<= 8),
                         has_more_after: bool, after_unkeyed: bool
DirectiveScope := namespace(list<bytes>) = 1 | block(end_unit_pos: uv >= unit_pos) = 2
DirectiveWitnessRecord := exact(keys: list<digest> strictly ascending,
                                namespaces: list<list<bytes>> strictly ascending, each non-empty,
                                unkeyed: bool) = 1
                        | unknown(reasons: list<uv> non-empty, strictly ascending) = 2
reason := not_using_directive = 1 | not_recorded = 2 | unrecorded_source = 3
        | incomplete_routes = 4 | fail_closed_path = 5 | no_route_evidence = 6
        | dependent_name = 7 | unresolved_name = 8 | unkeyable = 9
        | implicit_lookup = 10 | unrecorded_candidates = 11
```

Each `has_more` flag requires its sample to hold eight keys.

`witnesses` is Kiln's answer for the directive (Kiln `spec/ast.md`
§18.16.7), with every declaration under `--from` as the moved set
(namespaces included). `exact` lists what each witness found, by the
moved declaration it denotes: its unit key, the canonical path of a
namespace, or `unkeyed` for one with neither. An empty `exact` means no
lookup through the directive found a declaration under `--from`.
`unknown` carries the reasons of Kiln's gaps, by the codes above (the
reason's own declaration is not kept). A reason code outside the list
fails to decode.

*Version rule (WP-192 fix round 1, WP-320, WP-255, WP-266).* This unreleased fact uses
`FACT_BLOB_FORMAT` 1. The earlier unkeyed flags, the nested-member
trailer, the witness trailer and the later-member trailer are required. A blob without any of them
fails to decode.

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
that reports one of its rows**; the judge of the image decides that, not the
fold (§2.2).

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

#### Kind 29 — `owned_refs` (`FACT_KIND_OWNED_REFS`, Design 11 §1.3)

Each owned file's row lists the units under `from` that its text names.
Units use the same program-wide or TU-local keys as kind 1. The survey reads
every role and lookup kind in Kiln's main written-reference table. For a
resolved reference it takes the entity's unit and, if different, the found
declaration's unit, using Kiln's using-shadow record to reach its declaration.
A using-declarator contributes every target and named shadow recorded on its
enclosing using-declaration, including overloads beyond the row's first target.
A dependent reference contributes the units from its recorded definition-time
found set. A using-directive or namespace alias naming a namespace under
`from` contributes one witness, the first keyed unit from the namespace
that precedes the reference. Order comes from one Kiln-certified comparison.
The comparison must certify that the witness precedes the reference and
each other candidate whose position before the reference is still possible.
When every candidate is certified at or after the reference, there is no
witness. Where Kiln cannot certify the answer, the reference's known owned
files are incomplete.

File each reference under its owned expansion and token spelling files. Kiln
provides both locations. Each valid range stays within one location entry,
whose tokens have a single expansion file and a single spelling file. A spec
miss, `REF_INEXACT` row or faulty range marks its known owned files incomplete.
Kind 7 continues to cover references from the per-specialisation tables.

```
OwnedRefsFact := incomplete: bool, units: list<digest> (strictly ascending)
```

An empty list requires `incomplete`. The survey counts the encoded kind-29
payload bytes per observer in `m4.survey.owned_refs_bytes`.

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
   naming each such observer and its first error; `09` §3.1). A run that only
   lists its causes goes on without an observer that the extract refused,
   whatever the reason, and publishes nothing (WP-992 and WP-1007,
   `spec/landed/migrate/WP-1007.md`). A missing shard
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

Policy entries (`§7`) are resolved without parsing printed C++ names
(`224r` §1.3 & §3). A target is trimmed and stripped of any leading `::`
(`Policy::parse` canonicalises this; `Policy::validate` enforces it). First,
before resolving any entry:

1. **Old-blob guard.** If any ingested `OwnershipEntry` had neither
   `has_designator` nor `no_designator` set (`§2.2` kind 1) and the policy
   contains any non-`@`, non-wildcard `stay`, `moves` or `only` entry, the fold
   fails closed immediately with `FoldError::BlobWithoutDesignators` naming the
   least offending file.

Then each `stay`, `moves` and `only` entry is resolved in policy order
(`adl-hook` entries are consulted by S4, not resolved to entities). An `only`
entry takes the target forms of `stay` and is resolved by the same steps:

2. **`@<hex>` (unit-id prefix; `spec/model.md` §3.1).** If the target starts
   with `@`, the 16 to 64 lower-case hex digits are resolved through
   `slip_model::unit_ref::resolve` over all observed unit ids (raw `KeyId` for
   program-wide entities, `local_unit_key(KeyId, file)` for TU-local entities):
   - One match: binds that entity (mapped through SF-I2 below).
   - Two or more matches: fails the fold with `FoldError::PolicyAmbiguous`,
     listing every matching unit with its full 64-digit unit id.
   - Zero matches: fails the fold with `FoldError::PolicyNamesNothing`. If the
     digits prefix the raw `KeyId` of any TU-local unit(s), the diagnostic lists
     their unit ids and declaring files as a hint; `@<raw KeyId>` never binds.
3. **`<path>::*` (namespace wildcard, `stay` and `only`).** If
   `is_wildcard_target` holds (trailing `::*` outside `(...)`), matches every
   observed entity whose `namespace_path` has `<path>` as a prefix. Zero matches
   fails with `PolicyNamesNothing`. `namespace_path` is the path the extract
   records (§2.2, kind 1): an unnamed namespace below `<path>` is a segment
   `(anonymous)`, so its TU-local units are reached; an inline namespace is a
   segment of its own and is never elided, so `<path>` names it when it lies
   between `--from` and the units (`legacy::v1::sys::*` for
   `namespace legacy { inline namespace v1 { namespace sys {`; `legacy::sys::*`
   names nothing there; `tests/transform/migrate/only-wildcard-*`).
4. **Name target (`slip_model::designator::Index`).** `N` is the set of observed
   entities whose `Designator` has a **rendering** byte-equal to the target. A
   rendering is `seg::seg::…::spelling`, where an unnamed segment renders as
   `(anonymous namespace)` and is never elided, and any subset of elidable
   (`inline && !unnamed`) segments may be omitted (when a designator has more
   than 6 elidable inline segments, only the full rendering and the fully elided
   rendering are indexed). No whitespace normalisation is applied.
   - If `N` is non-empty: let `L` be the interim label set (step 5) for the same
     target. If `units(L)` contains any unit not in `units(N)` (`L ⊄ N`: a
     label of one entity reads as the name of another), the fold fails closed
     with `FoldError::PolicyAmbiguous` listing every unit in `units(N) ∪ units(L)`.
   - Otherwise, the entry binds **all of `units(N)`** — every overload, every
     function template of that name, a class and function sharing a name,
     `block_first` and `friend_first` entities, every explicit/partial
     specialisation and deduction guide of those templates, and TU-local
     entities of that name in every file. There is no ambiguity guard on name
     targets.
   - Whenever `units(N)` contains two or more distinct units, the fold appends a
     note to `FoldOutput::notes` listing them with their `unit_ref::short_labels`
     unit ids (`policy: <directive> <target> binds <n> units: …`).
5. **Label target (interim, ledger row 73; replaced by Kiln KQ2 / WP-3872).**
   Consulted for binding only when `N` is empty. `L` is the set of observed
   entities whose normalised label equals `normalise_signature(<target>)`. An
   entity's label is computed from its display `name` and structured Kiln
   `Designator` and per-blob inline-namespace metadata only (never by scanning
   text for `::`):
   - If `designator` is present (`qualify_display_with_designator`): when
     `designator.how == BlockFirst` or every segment in `designator.scope` is an
     elidable inline namespace (`all_scope_inline()`), every segment of
     `designator.scope` is prepended to `name`; when `designator.scope` begins
     with one or more elidable inline segments whose first non-elidable segment
     is unnamed (`inline namespace legacy { namespace { ... } }`), **only** those
     leading elidable segments are prepended (so `(anonymous namespace)::...` is
     never double-prefixed); otherwise `name` is left as is.
   - If the entity has no designator (`no_designator`), is its own unit
     (`ever_unit`), and every prefix of its `namespace_path` was observed as an
     inline namespace in the blob supplying `name` (via `OpeningRole::inline` or
     `Designator::scope`), `name` is prefixed with `namespace_path`.
   - The resulting string is normalised with `normalise_signature`.
   - Entities in `L` are mapped to distinct unit ids via SF-I2 (`units(L)`)
     before checking multiplicity (so two members of one unit are one unit, not
     ambiguous).
   - If `L` contains two or more entities mapping to two or more distinct units,
     the fold fails closed with `FoldError::PolicyAmbiguous`, naming every
     matching unit with its full 64-digit unit id in ascending order:
     ```
     policy: <directive> <target> is ambiguous: matches <n> units:
       <name_1> (@<key_1>)
       <name_2> (@<key_2>)
     disambiguate with `<directive> @<key>`
     ```
   - Otherwise, binds `units(L)`.
6. **Nothing matched.** If both `N` and `L` are empty, the fold fails with
   `FoldError::PolicyNamesNothing` (`policy: <directive> <target> names no entity`).

**SF-I2 unit mapping.** A matched entity that no observer saw as its own unit
(`!ever_unit`) and whose ownership entries record its enclosing unit(s)
(`!units.is_empty()`, e.g. an anonymous union's member or a member
specialisation) maps to those enclosing units, and (for non-wildcard entries)
`FoldOutput::notes` records that the policy applies to the unit.

**Specialisations.** Pinning a template specialisation (by `@<hex>` or label) is
allowed and stays with reason `S3Policy`; S7 and `check_ties` keep its primary
template and sibling specialisations on the same side, so pinning a
specialisation pins its template's family.

**Bindings report.** `FoldOutput::bindings` records, in policy order, one
`PolicyBinding { entry, form: PolicyTargetForm, units: Vec<Digest> }` for each
`stay`, `moves` and `only` entry (`form` is `Key`, `Wildcard`, `Name`, or
`Label`; `units` are the distinct bound unit ids in ascending order).

**`only` (the allow-list; WP-396, design breadth plan §4.1).** A policy with at
least one `only` entry moves at most the units its `only` entries bind (their
union, after SF-I2): every other owned unit under `--from` is seeded into the
stay set by S3, arm `outside_only` (§4.3). It is fold-only: map, reduce, apply
and verify see a larger stay set and nothing else, and every unit it keeps is
exported to `kept` like any stayer (verify proves it `held`). A policy with no
`only` entry resolves, seeds and encodes exactly as before (the basis is byte
for byte the same; `policy_without_only_basis_digests_are_unchanged`).

### 4.3 Stay set fixed point (S1, S1g, S2, S3, S6, S7, S8, physical friends and pluggable rules)

`FoldOptions::derived: Derived` (`Derived::Unwired | Derived::Wired`, with no
`Default`: every caller chooses explicitly; WP-254, OWN-G3) controls whether
derived edits to `--rebuilt` files are wired.

The stay set maps `KeyId -> non-empty sorted set of StayReason`:

1. **S1 (`S1Dependency`)**: every entity with `ever_dependency == true` in any
   ownership fact stays.
2. **S1g (`S1gGenerated`, WP-254 OWN-G3, design 254r)**: under
   `Derived::Unwired`, every owned unit with `rebuilt_opening == true` in any
   ownership fact (§2.2 bit 5: a binding token of one of its declarations is
   spelled in a `--rebuilt` file) stays with `StayReason::S1gGenerated` (never
   overridden by policy `moves`) and is counted in `m4.fold.generated_held`.
   The decision per declaration is, first match wins: S1 (P1 says dependency)
   > S1g (some binding token is rebuilt-spelled) > a named refusal (some binding
   token is not a plain owned file token: `macro_body` on an opening; the
   declarator's arm is WP-249) > moves. **One opening class** (design 254r2
   §2.3) decides, for every root `--from` opening, whether Slip may edit it,
   from two total inputs: `N`, `decide` over the name token of each opening on
   its `--from` chain (`Rebuilt` when any is rebuilt-spelled, `Editable` when
   every one is a plain owned file token, `Uneditable` otherwise, `Outside`
   included), and `W`, the class of the file the opening lies in (the
   expansion file of its start; `Owned`, `Rebuilt`, `ReadOnly` with unlisted
   files, or `NoFile`):

   | N \ W | `Owned` | `Rebuilt` | `ReadOnly`, `NoFile` |
   |---|---|---|---|
   | `Rebuilt` | RebuiltRoot | RebuiltRoot | RebuiltRoot |
   | `Editable` | Owned(Editable): planned, renamed or split | RebuiltRoot | Foreign |
   | `Uneditable` | Owned(Uneditable): the `macro_body` block refusal | RebuiltRoot | Foreign |

   The ownership fact, H-M (§9) and the block planner match on this one class.
   A RebuiltRoot is never edited: its units have bit 5 (`S1g` here) and H-M
   runs on it; an opening that lies in a rebuilt file is one whatever names it
   (`namespace LNAME {` in a rebuilt file, `LNAME` from an owned or read-only
   macro: `S1g`, not a refusal, since the hold follows from the lists alone and
   a move would leave the untouched rebuilt declaration undefined). Owned(·)
   is the owned path. A Foreign opening is not planned and not `S1g`; its
   units are P1's (an owned fragment included inside a read-only opening fails
   the extract closed, `unit_unknown`, SF-G2). A macro that spells only the
   `namespace` keyword (also `inline namespace`, or `namespace` with
   attributes), whichever file defines it, binds nothing: the binding token is
   the name. When the name is a plain token of an owned file the opening is
   Owned(Editable): it is renamed, or split, like any other owned opening, and
   the keyword's macro is untouched. What a `{` or `}` that comes from a macro
   means is the block renderer's question when it must split the opening, not
   an ownership question. The units of a **rebuilt root** are enumerated by the
   one derivation of a member's units (`members.rs::member_units`), as an owned
   opening's are, with one named difference: a `using enum`'s own content key and its shadows are written for a
   rebuilt root (ledger row 73). The kept export decides nothing about a key:
   every stayer whose text stays and that is not a dependency in every observer
   is exported to `StaySetPart.kept` / `local_kept`, a rebuilt root's as an owned
   block's (a non-unit key such as a member specialisation included, which
   follows its unit by SF-I2's `S7Primary`); what a non-unit key means is
   `cover()`'s answer and verify's (`verify.md` §9.2), so `slip verify` accepts
   the unchanged rebuilt file and guard RB stays quiet. A rebuilt fragment
   included inside an owned `--from` opening is bound by that opening's owned
   name token: `rebuilt_opening == false`, not held by `S1g`, and it moves with
   its enclosing owned block (`09` §10 row 1), unless a declaration in it
   writes its own qualifier through `--from` (`int legacy::S::m() {}`): that
   rebuilt qualifier binds by B-qual (§2.2 bit 5), so `S` stays `S1g` and the
   owned block splits around it. Under `Derived::Wired`, `S1g` is not applied.
3. **S2 (`S2DeclaredOnly`)**: For an entity declared in owned code,
   `Used` or `Unknown` in any observer and no definition in any observer
   holds its namespace-scope unit. For a declared-only member, this is
   its enclosing class or primary template unless another observer
   declares the entity at namespace scope. Policy `moves` for the
   entity or its unit overrides S2. Unevaluated references go through
   the ordinary rewriting and verification rules.
   In a closed world that holds, a declared-only member whose key is in
   `class_allocation` in every observer that records it as `Used`, and is
   `Unknown` in none, does not hold its class
   (`spec/landed/migrate/WP-780.md`).
   Old declaration rows retain their legacy rule when kind 37 is absent.
   The T2 report lists entities with positive ODR-use evidence and no
   observed definition.
4. **S3 (`S3Policy`)**: every entity matched by policy `stay` (including
   `stay <namespace>::*`) stays (arm `policy`). **Arm `outside_only`**: when the
   policy has an `only` entry (§4.2), every owned unit under `--from` (an entity,
   program-wide or TU-local, with `ever_owned` and `ever_unit`: the units the
   mover census of Pass 5 checks) that no `only` entry binds stays too, with
   the same reason. `stay` wins over `only`: a unit both bind stays with the arm
   `policy`. A member that is no unit of its own is never seeded; it follows its
   unit (step 7). A unit an `only` entry binds is seeded by nothing here, and
   S1, S1g, S2, S4, S6, S7, S8 and the physical-friend ties still apply to it:
   it can end as a stayer. Every such unit has a line in `FoldOutput::notes` (so
   in the survey report's `notes:`, §10) after the fixed point, in policy order
   then unit-id order: `policy: only <target>: <name> (@<id>) stays (<first
   reason>; arm <arm>)`, the reason and arm being the stay explanation's
   (`StayWhy`). The counter `m4.fold.outside_only` (present only when the policy
   has an `only` entry) counts the units the arm seeds, whatever else holds them.
5. **S6 (`S6Pin`)**: every entity in `pins` stays.
6. **S8 (`S8Frozen`, Design 11 §1)**: the fold takes a frozen set of selected
   observer IDs and their first failed maps through `FoldOptions::frozen`. It
   uses the canonical owned input paths of the round-zero survey shards to
   find the selected readers of each file. An owned file is unvouched when it
   has at least one selected reader and every selected reader is frozen.
   - **S8a:** seed each unit declared by an unvouched file from kind 1
     (`entities` and `local`) of a frozen reader's blobs for that file.
     Use a local unit's file-scoped key. An entry with a covering `unit`
     seeds that recorded key.
   - **S8b:** seed each unit the unvouched file names from the same reader's
     kind-29 `owned_refs` blobs, including any recorded namespace witness.
     An incomplete blob contributes its keys and is listed in the explanation.
   - A mapped reader vouches for its whole file. Neither arm seeds units
     from a vouched file. Policy `moves` overrides S2 alone. The fixed point
     propagates S8 seeds through the existing ties and lookup rules.
   - The counter `m4.fold.s8_units` counts units whose only stay reason is S8.
     The `frozen-explain.<round>` store report lists frozen observers by
     decreasing marginal count (then by main path). For each observer it
     records the main file, first failed round and map cause, all unvouched
     owned inputs from the selected readers' survey shards, incomplete blob
     IDs, and the directly pinned unit keys and ownership names. Its marginal
     count counts keys that only this observer directly pins. The totals give
     the fold's movers, stayers and S8-only stayers.
     The U5 report supplies movers before S8 from the control run.
7. **Fixed-point loop**: bounded by `FoldOptions::max_fixed_point_steps`
   (default `10_000`; exceeding it fails closed with `FixedPointLimit`),
   repeatedly apply:
   - **S6 ordinary definition-time lookup (`S6Pin`)**: validate and read
     the holder and found unit of each kind-35 pair. If either stays,
     including a fixed or keyless pinned endpoint, its peer stays. The
     frontier visits the pairs in both directions until no new stay is
     added. With no stay seed a pair can move together.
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
   - **S4 (`S4Adl`, WP-226, F1-ADL §3.3)**: implemented as a [`FoldRule`]
     registered by default in `FoldOptions::new`, reading fact kind 7
     (`lookup_holds`).
     - **Pre-fixpoint unit check (WP-226 FR1 F1):** before the fixed-point loop
       begins, all ingested `(file, HoldRow)` entries are sorted canonically by
       `(file, site, class, routes, holder)` and every `UnitRef::Keyed(k)` in
       `holder`, `found`, `ord_udir.directives` and `adl_ns.bringers` (using
       `local_unit_key` for TU-local units) is verified to name a known fold
       unit: either recorded in `all_member_units` (and not marked
       `ever_unit == false` in `ownership`), or an all-observer dependency unit
       (`ever_dependency && !ever_owned && ever_unit`). Any other key —
       including an unknown key on an otherwise-live row or an SF-I2 non-unit
       member (`ever_unit == false`) — fails the fold closed with
       `FoldError::UnitUnknown` (`unit_unknown`), or is a plan gap (WP-992,
       `spec/landed/migrate/WP-992.md`). The fold never maps a
       non-unit entity to its enclosing unit.
     - **Liveness:** under the current step's immutable stay-set snapshot `σ`
       (`Keyed(k)` stays iff `k ∈ stay_set`, otherwise moves; `Pinned` and
       `Fixed` always stay, `σ = S`), a route is *alive* iff:
       - `adl_ns(B)`: `σ(found) ∈ σ(B)` (the found declaration stays on the side
         of at least one bringer — a disjunction, not an iff);
       - `ord_ns`: `σ(found) = σ(holder)`;
       - `ord_udir(D₁…Dₙ)`: `σ(found) = σ(Dᵢ) = σ(holder)` for **every** directive
         `Dᵢ` of the path (sufficient; WP-245).
     - **Batched per-step repair:** a row with no live route under the step's
       snapshot `σ` is violated. Each route's smallest repair (deduplicated,
       sorted list of moving keyed units to add to the stay set) is:
       - `adl_ns`: if `found` moves and all of `B` stay, `[found]`; if `found`
         stays and all of `B` move, `[min(B)]` (least key);
       - `ord_ns`: `[mover]` (the moving end of `{found, holder}`);
       - `ord_udir(D₁…Dₙ)`: every mover among `{found, D₁…Dₙ, holder}`
         (deduplicated, ascending).
       For each violated row, choose the repair minimising
       `(repair.len(), route_kind_rank, repair)` — **fewest units**, then
       **route order (ADL first: `adl_ns` < `ord_ns` < `ord_udir`)**, then
       **least key** (lexicographically ascending sorted repair key list).
       All rows violated in the step are evaluated against the same snapshot `σ`
       (batched Jacobi step, independent of row order), and the union of chosen
       units is added with `StayReason::S4Adl` and iterated with S7 to a fixed
       point. The stay set only grows and adding stays can always repair any
       validated row, so `S4Adl` terminates with no refusal.
     - **Canonical witness and fold report:** ingested rows are sorted and
       deduplicated by `(file, site, class, routes, holder)`. In the first
       fixed-point step in which `S4Adl` chooses a key `k` (not yet in
       `stay_set`), its **canonical witness** is the lexicographically least
       `(file, site, class, routes, holder)` row among the rows violated in that
       step whose chosen repair contains `k`; once recorded, `k`'s witness is
       never overwritten. After convergence, `FoldOutput::notes` lists each key
       in `stay_set` carrying `StayReason::S4Adl`, in ascending `key` order,
       with its canonical witness: `s4_adl: \`<name>\` (<key>) stays via <class>
       at <file>@<site>` (or without `<name>` if not in `ownership`).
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
8. **Lookup-hold guard (`adl_hold`, WP-226, F1-ADL §3.3)**: after the fixed
   point (and step 7), every ingested `lookup_holds` row (fact kind 7) must
   have at least one live route under the final stay set, except an `h_reach`
   row whose function stays (a lost reach, `spec/landed/migrate/WP-407.md`);
   otherwise the fold fails closed with `FoldError::AdlHold` (`fold: adl_hold: lookup hold (<class>)
   at <file>@<site> has no live route after the stay-set fixed point`),
   mirroring the tie guard. `AdlHold` fires if a fold runs with a custom rule
   set omitting `S4Adl`, on a direct `check_holds` call with a degenerate or
   unrepairable row (empty `routes`, empty `bringers`, or missing `holder` on
   an ordinary route), or if any post-fixpoint mutation or rule defect leaves a
   hold row without a live route. When `S4Adl` runs after the pre-fixpoint unit
   check on valid kind 7 facts, every row is repaired to a live route and SF-I2
   cannot alter any key named in a hold row.

The `kept` (program-wide) and `local_kept` (TU-local `(raw_key, file)`) lists
in `StaySetPart` are the stay set minus every entity that is a dependency
entity in *every* observer that declares it (`ever_dependency && !ever_owned`),
regardless of any other stay reasons. Every owned stay-set key (i.e. every key
not excluded as an all-observer dependency) MUST appear as a `MemberUnit` or in
`outside` (status `outside_opening`) in at least one `MembersFact`; otherwise
the fold fails closed with
`FoldError::UnitUnknown` (`unit_unknown`), never silently moving a staying
entity. A run that lists its causes leaves the key out of `kept`, says so,
and publishes nothing (WP-992, `spec/landed/migrate/WP-992.md`). A key no ownership entry names is not known to be a dependency, so
it is checked as owned; the extract gives every key a friend tie names an
entry (kind 1; a block-scope tie's ends are listed by the digest already), so a read-only one is exempt by its entry, never by a weaker
guard (WP-192 review C2).

**Contract E1: what `kept` holds** (WP-220 fix round 4, design 220r2 §4).
`kept` and `local_kept` hold the pre-image key of **every keyed unit whose
text stays** in a namespace the rule leaves, less the entities that are a
dependency's in every observer. A unit here is a unit as `slip units` lists
it. In particular: a using-declaration that stays, and each of its
using-shadows (the extract writes a `MemberUnit` row for each shadow at the
using-declaration's span, so the shadow shares its disposition;
`relocate_render`, `stay_set_holds_a_kept_using_declaration_and_its_shadows`),
wherever its row is written (directly, `#include`d, in a block collected
whole, or at a foreign declaration's home span;
`stay_set_shadow_variants`). Known exceptions remain, open cases where the
planner and verify disagree: a unit whose text stays is in neither list,
verify counts it `direct` (stale, `spec/verify.md` §9.2) and the run is
`not_verified`, so they fail closed (classes P1 of `relocate_render.p1`):
the unnamed object of a namespace-scope anonymous union that stays
(`anonymous_union_object`, keyed `legacy::(unnamed)`); a using-directive
that stays, in a block a keyless unit holds or written by a macro with a
kept unit (`using_directive_unkept`, keyed `legacy::(unnamed)`); and a
`using enum` that stays (`using_enum_unkept`): it is content-keyed
(`legacy::<using_enum …>`, so no `kept` line can name it), and its
using-shadows are not kept either, since the fold's pin for a shadow,
`stay legacy::<enumerator>`, binds no entity today (review 220e N1;
`stay_set_holds_a_kept_using_enum_and_its_shadows`, ignored until the
binder takes it); and a two-view migration that moves a class template
carrying an unresolved `FriendFormKind::Specialization` row while a staying
old-root dependency retains a losing candidate (e.g. a `requires false`
overload), where `verify` over-refuses because the unresolved row compares
`found` by referent (`spec/digest.md` §2.4, WP-238 re-check b SF2;
`wp238_fr1_two_view_dep_loser_tmpl_overrefuse`). A writer of a
declared file writes one `stayer @<id>` line per unit id of the
two lists (`spec/model.md` §3.1: a `kept` key as it is, a `local_kept`
entry's `local_unit_key(key, file)`), verbatim, and decides nothing about a key (`spec/verify.md` §2.3,
"`stayer`, and what covers a stayer"; `docs/design/09-namespace-migration.md`
§12.1).

**The mirror (WP-175 fix round 6).** Every owned **moving** key (an entity
with `ever_owned == true` outside the stay set) MUST likewise appear as a
`MemberUnit` or in `outside` in at least one `MembersFact`; otherwise the
fold fails closed with `FoldError::MoverUnknown` (`fold: unit_unknown: owned
moving unit …`): its uses would be requalified with nothing moving its
text. In a run that lists its causes the unit stays instead, and nothing is
published (WP-992, `spec/landed/migrate/WP-992.md`). Every kind is checked (WP-175 fix round 7, SF-G2): an entity is
exempt only when no observer's ownership entry has `is_unit` (§2.2, kind
1), that is a class member whose unit is its class (`template <> template
<> int S<int>::mt<int>(int)`, a member partial specialisation, a member
deduction guide) or an anonymous union's member; an entity first declared
at block scope is its own unit and is checked (fix round 8). This is the
second line:
the extract's completeness check (§2.2, kind 3) fails a translation unit
closed first, for units of every kind.

### 4.4 Block dispositions (M1–M3), refusals and stayer runs

For each owned namespace opening `(file, open_offset)` merged across all
observers (union of `members`, union of `barriers`, union of `unkeyed`, and
the set of distinct `(namespace_path, in_included_root)` views), the stayers
and movers of nested openings in the same file are counted by offset
containment (`parent.body_lo <= child.open_offset && child.close_offset <=
parent.body_hi`). Dispositions come from **parsed members only** (D-skip,
WP-252, design 195-Ka §2.3, 195r §2.2):

- **M1 (`AllMovers`)**: zero total stayers in this opening and its nested
  openings (`runs` is empty).
- **M2 (`AllStayers`)**: at least one total stayer, zero total movers,
  **skipped group or not**, and not enclosed by a `Mixed` opening (`runs` is
  empty); and every opening of a root kept whole under "Empty pin sets" below.
- **M3 (`Mixed`)**: otherwise: the subtree holds a parsed stayer and a parsed
  mover, or a nested opening holding stayers sits inside a `Mixed` outer
  opening (so its stayers are wrapped at the innermost level up to the root).

**D-skip.** A skipped group at member level that no reading parsed (an
`#if 0`, the other alternative of an `#if`/`#else`) decides no disposition:
it goes where the bytes around it go, and the survey reports it `uncovered`
(kind 25, §10) with the block. Nothing in an `AllStayers` block changes, so
no observer of the plan can be broken by keeping the group with it; the
usual shape is `#if A` / one definition / `#else` / the other definition of
the same entity, where moving the unread alternative away from a staying one
is wrong whenever that configuration is built. Until WP-252 an **unread**
group (WP-193 fix round 4, OPEN-2: no observer parsed it) made the block
`Mixed` (`09` §5.2's old reason: a mover no observer parsed may hide there),
so an all-stayer block was renamed whole with its stayers (`ABIBreak.cpp:12`
of LLVM `lib/Support`, 195r P2-1). The fold no longer reads skipped groups
for a disposition.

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
- Owned included file with `in_included_root == true` and `Mixed` disposition
  -> `include_split` pinning the block's subtree movers across every view.
  (Until WP-193 K3, also any non-`AllStayers` block whose observers disagree
  on `(namespace_path, in_included_root)`; that check is now part of the
  reading guard's role-list equality, on the root.)
- Macro-written braces (`body_lo == open_offset` or `body_hi == close_offset`)
  on a `Mixed` block or a root `AllMovers` block use a Rule M cut when the
  root has the kind-42 record below. The cut preserves the written macro
  header and resumes the namespace in file text at the first mover. The
  mapper publishes cuts only after Kiln certifies the projected segments
  and accounts for their members. Without the kind-42 record, the fold
  records `macro_body` on the root, pins its subtree movers and suppresses
  partial wraps along the ancestor chain (`09` §5.3).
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
- **The reading guard** (WP-193 packages K2 and K3; WA-K1, WA-K3). Every
  reading (§2.2, kind 33) of the file, in every blob, must account for each
  block whose decision lets the map write inside its extent `[open_offset,
  close_offset)` (`AllMovers` and `Mixed`; an `AllStayers` block writes
  nothing here): (S) the extent lies inside one of the reading's skipped
  groups (a `probed_only` reading lexes nothing), or (A′) the reading's role
  list at `open_offset` is non-empty, every row is complete, and it equals the
  list of every other reading that lexes the extent (the same rows: component,
  absolute path, name range, spelled bit, inline, `in_included_root`,
  `under_from`). The invariant (design revisit of 2026-12-01 §1, use
  unanimity): the edit replaces the name token only if every reading that
  lexes its bytes parses it in the role the edit assumes. A reading that lexes
  the extent and records no opening there (a class head, a base clause, a
  stringized macro argument), or another namespace there (`other::legacy`, an
  enclosing inline namespace, a nested-name definition), or a row that did not
  write its block row (`complete` non-zero), or a name made by a macro in one
  reading and spelled in another, makes the block **unaccounted**: it
  refuses `include_split` on its root opening, pinning the root's subtree
  movers, and no block of the subtree has runs; with no mover the root is
  kept whole. The note names the reading and the reason or the first field
  that differs. An **opaque** reading refuses the same way, with cause
  `kiln/per-inclusion-reading` in the note. When the lists agree but the row
  of `--from` is not spelled in the file in any reading (a macro writes the
  name), the fold uses the same Rule M cut when the root has kind 42.
  Otherwise it records `macro_body` on the root with the same pins. Kind 36
  supplies the refusal cause. A refusal note uses `kiln/token-uses:<cause>`,
  with `other_role`, `pasted`, `stringized`, `dropped`, `invoked`,
  `directive_use`, `record_gap`, `read_only_definition`, `macro_brace`, or
  `no_owned_body_token`. `record_gap` covers a lexing observer without fate
  evidence, an opaque reading, or a root whose disposition is unknown.
  `rename_projection` and `wrap_projection` name the all-mover and mixed
  fate outcomes that allow the fold to try a file-text cut. A mixed
  member-level invocation reports `mixed_member_invocation` at its span.
  Counters: `m4.fold.unaccounted`, `m4.fold.opaque_reading` and
  `m4.fold.macro_name`. The check is per reading, not per blob: one inclusion
  recording the opening does not account for another inclusion of the same
  blob. It never refuses a file merely for being read many times.
  Over-refusals it accepts: a reading whose opening starts at a macro that
  expands to nothing there and to `inline` in another reading records it at
  another offset (Kiln's extent starts at the first token); an opening header
  skipped where its body is lexed; a nested `AllMovers` block the map writes
  nothing in.
- **One writer, two rows** (WP-193 K3). Every opening of a blob's kind 3 row
  has a complete role row in the same blob's kind 33 row with equal `open`,
  `name` and path, unless that reading has an opaque instance; otherwise the
  blob is malformed (`BadBlob`).
- **Completeness** (WP-193 packages K2 and K3). The plan's ownership
  (`FoldOptions::ownership`, not optional from K3) gives the owned inputs:
  every owned input of every shard must have a blob of that observer holding
  a kind 33 row, and a shard with no inputs fails; any blob recording an
  opening (kind 3) and no kind 33 row fails. Either fails the fold
  `MissingReading`.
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
  unit alone) no refusal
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
- **Rule H-F, `stay_not_honoured`** (WP-252, design 195-Ka §2.2; **RQ-13**:
  every stayer of a root that is not kept lies in a run, or the root refuses
  `stay_not_honoured`). Placement honesty H: every
  member declaration under a root opening the plan writes lands on the side
  the stay set gives its unit. The fold decides it, after the dispositions and
  every other refusal above, and before the runs are recorded. For every root
  opening `R` that is not `AllStayers` (the plan would rename it), every
  opening `B` of `R`'s subtree and every direct member `m` of `B` (the members
  fact merged over every observer and reading) whose unit stays: `m` is
  **covered** iff `FoldOptions::wraps` is `Wired`, `B` is not refused, and a
  stayer run of `B` itself holds `m`'s extent (`run.lo <= m.lo && m.hi <=
  run.hi`). A barrier or a member refusal excludes an ordinary run. A
  certified enclosing span can cover the whole barrier or refused member.
  If a certified span contains both stayers and movers, it reserves a run for
  the next round. This round `R` refuses with the movers of the reserved spans
  and skips its own edits. If any stayer lacks either form of cover, `R` refuses
  `stay_not_honoured` (`BlockRefusalKind` 7) at `(open_offset, close_offset)`,
  pinning `R`'s subtree movers across every view (read from the members fact,
  never from one observer's parse), and no block of `R`'s subtree has runs.
  The pins are never empty (after D-skip a root with a stayer and no mover is
  `AllStayers`), and staying them makes `R` `AllStayers` next round, so the
  refusal cures in one round. It is recorded beside any other refusal of `R`
  (a site refused for two reasons says both). `wraps` has no default: every
  caller names `Unwired` or `Wired`. Production (`slip migrate run`, the
  survey) passes `Wired` from WP-300, when the map writes wraps (§9.2).
  `Unwired` stays for tests: no run is computed and no stayer is covered, so
  the rule reduces to **every `Mixed` root refuses `stay_not_honoured`**.
  Counters (`FoldOutput::counters`): `m4.fold.stay_not_honoured` (roots
  refused by H-F), `m4.fold.mixed_roots` (root openings whose disposition
  is `Mixed`; equal under `Unwired`), `m4.fold.hf_span_roots` (roots that
  refuse with only local spans' movers), `m4.fold.hf_uncovered_stayers`
  (uncovered member rows), and `m4.fold.hf_uncovered_macro_stayers`
  (uncovered rows with a macro barrier at the same span). (195r S2 designed this rule and it was
  not built; until WP-252 the map renamed every `Mixed` root whole, its
  stayers with it.)

**Stayer runs (design 194r §2.3, WP-300).** The fold reads **no file bytes**:
runs are decided from member rows only (`FoldOptions` still carries a file
source, which the fold no longer reads; `FoldError::FileRead` is never
returned). Under `Wraps::Wired`, for each `Mixed` opening that is not
refused, its direct member rows (the members fact merged over every observer
and reading: units, unnamed units, unkeyed units, barriers and nested
openings) are sorted by offset, and a **run** is a maximal sequence of
consecutive stayer unit rows of that one opening, in its one file, with
between them and at their ends:

1. no mover row and no nested opening (each ends a run; a nested opening's
   stayers have runs of their own, in its own block, until it is found to
   hold nothing else, below);
2. no unnamed or unkeyed unit row (each ends a run);
3. no barrier row of kind `Include`, `MacroExpansion`, `Unrecognised`,
   `SkippedGroup` or `ForeignOpening` (each ends a run and is never inside
   one; a stayer inside such a span is in no ordinary run);
4. `Directive` barrier rows may lie inside a run (a `#define` between two
   stayers); conditional balance is certified at map (§9.2, P-cond).

Two adjacent stayers are one run because no row lies between them, not
because the bytes between them are blank: the same rows give the same runs
whatever the bytes between them. Stayer rows at one range, or overlapping,
are one run. A run's `lo` is its first row's `lo` and its `hi` its last row's
`hi` (Kiln's `decl_extents.full` offsets as the members fact records them);
its keys are its stayers', strictly ascending. Ordinary runs are computed in
`O((S + M + B) log(M + B))`; under `Unwired` no run is recorded.

WP-430 records Kiln's two placement answers for a macro-spelled member.
Two admissible file-text edges with the same adjacent declaration permit an
ordinary run when the declaration is one member. Distinct members sharing
one checked span, including within a namespace or linkage block, retain their
`MacroExpansion` barrier and get a `MacroEnvelope`. An edge inside an
invocation retains the barrier. Missing placement evidence remains a barrier.
Keyless text and macro-written using or alias declarations retain their
existing guards. File cuts alone do not establish that a using or alias
declaration finds the same names on its projected side.

WP-430 also records `ConditionalEnvelope` and `IncludeEnvelope` spans from
complete conditional chains and inclusion directives in the PP record. Each
edge must admit a paste in the exact opening. A stayer excluded from an
ordinary run, or an ordinary run that would cut through a conditional,
uses the smallest enclosing certificate clear of nested openings, unknown
text and crossing member spans. Nested certificates covered by an outer
certificate share that outer run. Crossing certificates fall back to H-F.

**Openings that only stay (WP-932).** A part of a split opening that would hold no
declaration is not written. After H-F, from the innermost opening outwards, a
nested opening whose one run holds every row recorded in it gives that run to
the opening around it, as the range from its own `open_offset` to its
`close_offset`; the map then cuts around the opening and not inside it, and the
moved side has no empty copy of it. A run so given and its neighbour are one run
when no row of any kind lies between them, except that a run that is an envelope
stays its own. It takes both braces in the file's own text, at the same place in
every reading, no barrier of the opening around that shares text with it, and no
inline namespace among those that the opening names. For
a macro-opened root (kind 42 below) the cut at the first mover goes in the same
way before the outermost nested opening in which no row precedes that mover, so
the staying side has no empty copy either. An opening without any row is no
stayer, and moves as before.

An opening of an inline namespace, written with `inline` or not, is never cut
around: the cuts stay inside it, where the map refuses to write it again and the
root's movers are pinned. One opening of such a namespace can have the `inline`
that another is written without, and cuts around either could leave the two on
different sides, where the namespace is no longer inline.

Not covered: a barrier row beside the stayers, such
as a directive or an inclusion, is a row that no run holds, so the cuts stay
inside and the moved side keeps a part with that row alone; and an opening with
declarations of both sides is still opened and closed at each cut, also where
nothing is left before the first cut or after the last. That holds for the root
too: an empty `namespace acme { }` is written before a first run and after a last
one. It changes no lookup, as what moves declares `acme` in any case. A comment or
a lone `;` has no row and goes with the opening.

**Root movers (file extension 41, `BASIS_FILE_EXT_ROOT_MOVERS`, WP-300).**
After H-F, for every root opening of a file one of whose subtree's blocks has
runs, the fold writes one `RootMoverSet` into the file's extension row 41:

```
RootMovers   := roots: list<RootMoverSet>   non-empty; strictly ascending by `open_offset`
RootMoverSet := open_offset: uv             the root opening's (its BlockDecision's)
                movers: list<digest>        the root's subtree movers over every observer;
                                            non-empty, strictly ascending
                blocks: list<uv>            the `open_offset`s of the root's subtree's
                                            blocks in this file with runs (the root's own
                                            included); non-empty, strictly ascending
```

It is written before any pluggable rule's file rows (a rule that also emits
kind 41 is the fold error `duplicate extension row kind 41`) and omitted for
a file with no runs. It is the pin set of the map's one wrap refusal (§9.2):
a function of the basis and the root only, equal in every observer.

For a macro-opened root that keeps its original header, kind 42 carries the
first mover's file-text offset and the root's mover pins and stayer runs.
These roots use kind 42 in place of kind 41. The lookup on each observer
certifies the leading cut and later wrap boundaries before emitting
insertion claims. The brace groups and names it reopens come from Kiln's
`NamespaceDef` records.

```text
MacroRootCuts := cuts: list<MacroRootCut>  non-empty; strictly ascending by root open_offset
MacroRootCut  := first_mover: uv           strictly after the root's open_offset
                 root: RootMoverSet       the block list may be empty
```

### 4.5 Pluggable fold rules

Later packages plug new fact kinds and fold rules into the engine via
`slip_reduce::fold::FoldRule`:

```rust
pub trait FoldRule {
    fn name(&self) -> &'static str;
    fn fact_kinds(&self) -> &[u64];
    fn reset(&mut self) {}
    fn ingest(&mut self, file: &[u8], kind: u64, payload: &[u8], multiplicity: u64) -> Result<(), String>;
    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String>;
    fn report_notes(&mut self, _ctx: &FoldContext<'_>) -> Vec<String> { Vec::new() }
    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> { Ok(Vec::new()) }
    fn finish_root(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> { Ok(Vec::new()) }
}
```

### 4.6 The destination (`to_not_namespace`, root extension 32; WP-193 fix round 2)

Over every observer's kind-32 rows (a row whose `depth` or `macro_depth`
exceeds `rule.to.len()` fails the fold with `FoldError::BadBlob`):

- **`to_tail` (WP-193 package K1):** before reading any row, a rule whose
  `--to` writes more than one component past the parent of `--from`
  (`legacy => acme::v2`; not `a::legacy => a::acme`) fails the fold with
  `FoldError::ToTail`, an input error:

  ```
  fold: to_tail: `--to` writes `<tail>` past the parent of `--from`; a tail of more than one component is refused until Kiln records each opening's header (kiln/opening-header)
  ```

  Whether an opening can take such a tail (`inline namespace a::b` and
  `namespace [[attr]] a::b` are ill-formed) is a fact of the opening's header,
  which Kiln does not record (ask K-F); Slip does not read the header's
  bytes. WC1 and WC3 below are therefore not produced from package K1 (the
  extractor writes no `openings`, §2.2); they stay for older blobs.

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
  under `rule.from` must still refuse. The listed shapes (fix round 5) are a
  renaming reading with no unit (OPEN-3) and an unread skipped group beside a
  keeping reading (SF-E1), both `contested` (§8.3).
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
             | s1g_generated = 8
             | physical_friend = 9 | s8_frozen = 10
```

`StaySetPart.kept` (and `local_kept`) is the planner's single-source kept export
feeding both `stayer` lines and `slip declare`'s cover (`spec/verify.md` §2.3).
In addition to owned named stayers, WP-232 exports every keyed unnamed unit
(`NamespaceOpening.unnamed`) whose text stays in place (`AllStayers` root block,
including nested openings in its subtree, or inside a `StayerRun` of a `Mixed`
block), recorded in `entries` with `S7Primary` when absent; a `tu_local` unit
goes to `local_kept` with the file that scopes its id. Keyless units are
never exported.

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
                    runs:        list<StayerRun>     empty unless disposition == mixed, wraps are
                                                     `Wired` and no refusal of the root holds (§4.4)
                    refusals:    list<BlockRefusal>  strictly ascending by (lo, hi, kind)

BlockDisposition := all_movers = 1 | all_stayers = 2 | mixed = 3

BlockRefusal     := lo: uv, hi: uv, kind: BlockRefusalKind, pins: list<digest>
                    open_offset <= lo < hi <= close_offset; pins strictly ascending
BlockRefusalKind := include_split = 1 | macro_body = 2 | unkeyed_unit = 3 | nested_opening = 4
                  | to_ambiguous = 5 | stay_not_honoured = 7 (WP-252, rule H-F, §4.4)
                    6 is reserved (content_key_split, WP-232 fix rounds 1-2), never reused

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

The migration harness uses `verify_basis_with_surveys` for a round with
failed or missing maps. Each such observer supplies its identified
round-zero shard, with complete preprocessing, to reproduce the basis. The
other observers supply their successful plans and their section 41 evidence.
The round-zero shard supplies facts and inputs alone. Every selected observer
still contributes to the basis check, and only plans contribute edit claims.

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

`slip migrate survey` and `slip migrate run` read the file of `--policy`, or `--steps`, as a
steps file: `slip_model::migrate::Steps::parse` takes out the lines `rename`, `waive`,
`accept-change` ([WP-952](landed/migrate/WP-952.md)) and `waive-class`
([WP-963](landed/migrate/WP-963.md)), which are not in the basis digest, and reads the rest as a policy file.

A policy file is UTF-8 text parsed by `slip_model::migrate::Policy::parse`:

- Comments begin with `#` and run to end of line; blank lines are ignored.
- Each non-blank line has the form `<directive> <target>`, where `<directive>`
  is one of `stay`, `moves`, `adl-hook` (`09` §3.1, WP-178 ruling 4) or `only`
  (WP-396; §4.2, §4.3). Any other
  directive (including the withdrawn `stay-namespace` and `allow-overload`) is
  a parse error: `policy: <trimmed-line>: unknown entry`, where `<trimmed-line>`
  is the trimmed line text with any `#` comment stripped.
- Leading `::` on name targets is stripped. `stay <namespace>::*` (`09` §3.1)
  and `only <namespace>::*` are accepted and canonicalised with plain C++
  identifier validation on `<namespace>`. `only` takes every target form of
  `stay`. A `*` is a wildcard only as a trailing `::*` outside a
  function parameter list (`is_wildcard_target`; WP-193 fix round 5, SF-K1):
  a trailing `::*` on `moves` or `adl-hook`, or after a path that is not
  plain identifiers, is a parse error; any other `*` is part of the name, so
  every display Slip renders (`legacy::operator*`, `legacy::operator->*`,
  `legacy::P<type-parameter-0-0 *>`, `legacy::PM<int legacy::Q::*>`) can be
  written back as a `stay`.
- Key targets (`@<hex>`, WP-224 / 224r §2) have the form `@` immediately
  followed by 16 to 64 lower-case hexadecimal digits (a prefix of a unit id as
  defined in `spec/model.md` "Unit ids" and printed by `slip units`), are
  accepted only on `stay`, `moves` and `only` (never `adl-hook`), and must not carry a
  leading `::`. Targets containing `#`, `\r`, `\n`, or NUL, and malformed `@…`
  targets, are rejected by `Policy::validate` (and therefore by `BasisRoot`
  binary and JSON decoders).
  A pass after the first (`--passes`) looks the key up in its own input. If an
  earlier pass changed the key, the target names nothing there and the pass is
  abandoned (`policy_names_nothing`): the policy holds, and what that pass and
  the later ones would have moved stays. `stay <name>` is not affected.
- Duplicate `(directive, target)` entries, unknown directives and missing
  targets are parse errors naming the 1-based line number.
- Parsed entries are sorted canonically by `(kind, target)`, the kinds in
  code order (`stay` 1, `moves` 2, `adl-hook` 3, `only` 4; the basis's
  `PolicyKind`, JSON `stay`, `moves`, `adl_hook`, `only`), so policy line
  order does not affect the basis digest, and a policy without `only` sorts
  and encodes as it did before the directive existed. The same target under
  `stay` and `only` is two entries (`stay` wins, §4.3). `Display` on `Policy` renders each
  entry as `<directive> <target>\n`, which round-trips identically through
  `Policy::parse`.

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
WP-193's and had no reader before this field.) From WP-252 a root opening
refused by rule H-F (§4.4) writes `stay_not_honoured` (31), and beside the
fold's other refusal of the same root both reasons are in the entry; the pin
set is the root's subtree movers either way.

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
  it away). That is the limit for **a renaming reading with no unit** (fix
  round 5, OPEN-3): a block whose renaming reading declares nothing that is a
  unit (it is empty, or holds only a `static_assert`, a using-directive, a
  `using enum` or an empty declaration), or (SF-E1) one whose units all stay
  while a skipped group no reading read keeps it `Mixed` (§4.4), so the
  rename half is still written, with no subject. In the SF-E1 shape round 1
  pins the units (`pin legacy::f()`), which is necessary but does not cure:
  round 2 is `pin none`. Round 1 cannot tell: the block decision does not
  carry the unread group, and the map's reading alone cannot tell whether
  another reading read it (when one did, the pin cures). Each fails closed
  and edits nothing. Without a vocabulary in
  every such shard (any other transform, or a mix), the site has no pin
  set and no entry, so such edit sets keep their exact bytes and content
  ids. The entry's `reasons` is empty (§8.1). The flag is scratch state of
  the reduce (the run files' `ClaimVal`), never part of a shard or EDTS
  payload.

A `pin none` site does not end the pin loop while other sites of the round
still offer new pins (WP-295, R-loop; design 09 §11.3).

**Bounded rollback (WP-474).** At a fixed point (`pin_none` or
`stuck`), the run first pins any live mover the refusal names as its
subject. If none is available and no explicit residue budget applies,
the run withholds the reporting readers. A complete observer list
identifies them. For a sampled list or one without an observer, the
recorded inputs identify every reader of the refused physical file.
This applies to range and insertion refusals and to unproved guarded
pairs and stringized splits. A choice deferred by the judge remains
available once the hard refusal is repaired.

For a file-less subject refusal whose reporting set is sampled, read
the contributing maps again. A mixed follower uses every record of the
subject, including an unselected follower. A flag refusal uses the
records carrying that flag. The recovered population must match the
recorded observer count. A discrepancy loses the bound and withholds the
whole selection, even if every sampled observer was recovered. The set's
sample and bytes are unchanged.

For `header_units`, withdraw the selected G1 readers and the insertion
writers. G1 remains in force for the plan, so even an unrelated writer
cannot insert. A global refusal without a narrower bound, or a refused
file with no known reader, covers the whole selection. The result still
requires a complete verify of the base. The round records the original
cause. A withheld reader is frozen by S8 and contributes no claims.
No edit may survive in any of its inputs, even through another reader.
A shared write pins its live subjects, or withholds its remaining readers
if no subject is left. The run re-folds and checks the surviving image.
The pin and round limits apply before joining a repair.

With no surviving mover or write, a bounded repair can leave only
`no_edit`, plus `no_observer` if the run withheld every selected reader.
The run may then offer the base itself to the publication gate. The base
overlay binds the selected main files to their plan content and changes
no bytes. The refused edit set stays refused and is never applied.
A successful check of that candidate gives `base_verified`. Both the
identity candidate and any image after a fixed-point withdrawal require
a checked verdict without a rejected reader, a pre-image gap or an
unverified reader. Under the judged control a reader that is `unchanged`
(`spec/landed/migrate/WP-623.md`) is not an unverified reader: no edit
reaches any reader of the identity candidate. If the ordinary gate would
publish and this stricter check fails, withdraw the still-contributing readers that verify marked
unverified, including those with only a cleared nomination. Their causes
are `unverified` and `nomination_only` respectively. Re-fold and verify the
remainder, including the inputs of every withdrawn reader. Only a new
withdrawal earns another gate round. A reader already withheld may still
see a shared write, so try the shared-write repair above before concluding
there is no repair. A repeated unverified result alone cannot release the
image or earn another round. Readers without a pre-image remain separate.

An ordinary publication-gate repair alone does not impose that requirement
on later non-identity images. A nomination-only reader on such an image
continues to be reported as unverified.

**D-3, residue budget.** After the ordinary pin and directive fallback loop
settles, `slip migrate run --residue-budget N` may accept the remaining image
with up to N distinct incurable physical sites. With no option the run
admits no residue and can withhold readers as above. Corpus targets may
set a positive budget. With explicit zero, or if the list exceeds the
explicit budget, the ordinary refusal and withheld image are returned. Sites that can still
grow the pin or directive fallback set are processed before this decision.

A residue site is a located final site refusal for which the migration has no
usable pin (§11.9). Count it once per canonical pre-image file and byte range
(regardless of the number of observers or reasons). At an insertion the end
equals the start. The budget never admits a refusal of a subject or of the
whole edit set, an invalid edit geometry, a failed ownership check, or an
unresolved failure to map. All accepted namespace edits still form one
indivisible move. The other ordinary checks, including the check for edits in
files without a successful mapping reader, still apply.

The accepted run reports `residue` entries with `path`, `lo`, `hi`,
`expected_entities` (recorded keys, empty if no key was recorded), `reasons`
and `observers` (pre-image readers and reporting observers). The entries are
sorted by physical location and their lists are sorted and unique. The accepted
edit set and its overlay carry the residue evidence as content-bound data.
Every observer that reads a residue file in either image, or reported the
site, gets the outcome `unverified: residue` (§10.2 of `verify.md`). Corpus
reports include the sites and count beside movement and judge counts.

For `slip migrate run` (Design 11 U4), each fold uses the sticky set of
observers whose maps failed in earlier rounds (§4.3, S8). After the map,
join its newly failed observers and new pins before the next fold. Every
observer is mapped again, even after it freezes. A round may finish
`refusal_free` with failed maps when they are all represented in the frozen
set of its basis. A last round with a newly failed map stops
`map_incomplete`. The final edit set must have no replacement or insertion
in an unvouched file when all of its readers still fail to map.

**Publication gate (WP-250).** A stop that would publish an accepted edit
set first verifies its image against the pre-image (`verify.md` §4). A reader
is *rejected* when its post-image does not parse, or when it has a *definite*
finding outside the outcome tier, one that says that something changed: a
`changed`, `removed` or `added` unit, or a derived unit that is
`derived_changed`, `derived_only_pre` or `derived_only_post` (WP-609). A
template that a dependent use makes choose another function compares equal as
written; only its instantiation differs, so the derived row is the only
witness. No derived unit is exempt. An operand or a substitution unit is no
entity, but it names the entities an answer was made of, and for a lambda in
an unevaluated operand it is the one unit that says what the lambda calls.
The rule is one predicate over the report, the same for an ordinary run, the
site ladders, the judge's image and the repairs below. A conservative row
costs a move, as a conservative `changed` row of plain code does: verify
compares an entity by what it names, so a changed callee inside `sizeof`
rejects although the size is the same. The tier is the reader's own (section
49), also when another reader's failure voids it for the run.

A `side_effect_unplaced` finding is definite too, never in the outcome tier and
never cleared: Kiln's tables do not order the effect against what reads it
(`verify.md` §4 step 1b, WP-631), so no mode publishes it. In the
first pass a reader that reads no edited file does not have it (`verify.md`
§5.5). In a later pass of `--passes` it keeps it, because the image before is
itself an edited one, and that pass is not published.

An `indeterminate` or `derived_indeterminate` finding also rejects when both
images have the unit indeterminate and its *recorded part differs*
(`verify.md` §4 step 3, WP-609): what was not recorded is the same constant in
both, so something that was recorded is not the same. It rejects too when one
image alone has a definition that is not recorded completely and that a program
can miss although nothing names it (the mark *emitted unreferenced*): what is
not recorded of it does not matter, for all of it is new. The row names either
`recorded_part_differs`, apart from the changed kinds, because what changed is
not known by name. The relaxed comparison of step 2r is no way out of it: it
accepts a changed string (`strings_changed`), and beside an unrecorded part
nothing else speaks for the reader.

Any other `indeterminate` or `derived_indeterminate` finding, and residue, say
only that something was not recorded. They are report evidence and do not
reject: without site ladders the image is published, and the reader is
*published, not verified*. With site ladders, or once an image split a mover,
such a reader withholds the run instead
([WP-477](landed/migrate/WP-477.md#every-reader-is-accepted)), unless its
undecided rows are equal in both images and what its compiler emits decides it
([WP-794](landed/migrate/WP-794.md)). With site ladders the same comparison
also decides about a reader against which only rows of what a template could find
speak, `derived_changed` ones as well, unless something that was found may differ
([WP-908](landed/migrate/WP-908.md)), and `changed` ones that verify marked
sets-only ([WP-799](landed/migrate/WP-799.md)). So, without ladders, a reader
whose findings are all indeterminate, and that verify does not accept by
outcome, is published only when no unit that is indeterminate in both images
has a recorded part that differs, and no marked definition is in one image
only: in a unit indeterminate in both images, a
part that is not recorded does not hide the rest
(`wp609_gate::a_part_that_is_not_recorded_hides_no_change_beside_it`).

**Limit: what the recorded parts cannot show.** Without site ladders the image
is published although the program means something else in three cases, each
pinned in `wp609_gate`:

- a unit of both images is indeterminate in one of them only. The other has no
  recorded part to compare with, so the whole unit can have changed (WP-667);
- the changed name is inside the part that is not recorded, as the element type
  of an array of variable length (WP-644 records it);
- a reflection (`^^e`) of a function or a variable with C language linkage is
  recorded in neither image, and two namespaces declare the entity. The image
  can use the other one of g++ 16.1's two reflections (WP-772, below).

The programs of the last limit below come on top of these three. They concern
every mode.

A reflection of a type or of another entity as a template argument is recorded
(`digest-kinds.md` §10.8, WP-772). So no mode publishes an image in which it
makes another specialisation
(`wp609_gate::a_reflection_says_which_specialisation_a_program_uses`), except
for a reflection of a type, a member or a specialisation that has the address of,
or a reference to, an entity with C language linkage as a template argument (the
last limit below). The engine leaves the reader in the old namespace and
publishes the rest, if anything is left.

**Limits: reflections.** Each is pinned in
`wp609_gate::reflected_template_argument`:

- a reflection of the global namespace (`^^::`) in a read-only header: the engine
  and the ladders publish nothing, and the ordinary mode publishes
  (`known_loss_a_reflection_of_the_global_namespace_holds_the_file`);
- `^^legacy::n` of a namespace that moves keeps its text, and no mode publishes
  the image (`known_loss_a_qualified_name_of_a_namespace_that_moves_holds_the_file`);
- a type whose qualifier finds a namespace of the destination after the move
  (`dep::Class` where `acme::dep` has a `Class` too) keeps its user in the old
  namespace, with a reflection and without: the engine does not offer the
  spelling `::dep::Class` for a name that has a qualifier already;
- a reflection of a function or a variable with C language linkage is undecided,
  whether the image is right or wrong and in however many namespaces the entity
  is declared: the front end has one reflection for all declarations, g++ 16.1
  one for each namespace. The engine and the ladders publish no image that moves
  the declaration that has it. One reader that reflects a system function holds
  back its whole file in the engine, and the whole run with the ladders. The
  ordinary mode publishes the image, also when it is wrong, and names the file as
  not verified;
- a declaration of the moved namespace that has such a reflection in its name has
  an undecided key. No mode moves a specialisation with it as an argument. A
  function with it in a parameter's type (`int g(Key<^^::cv> *)`) ends the whole
  run in every mode with `fold_error` (`ownership_unkeyed`): nothing is
  published, not in unrelated files either;
- a reflection of a name that a using-declaration introduces is rejected by the
  front end, and the run ends. That is right where the using-declarator is not
  reflection-transparent ([expr.reflect]/5.1, [namespace.udecl]/17). It is a
  loss where only an inline namespace is between (`using v1::cv;`);
- a reflection substituted into an alias template, a constraint or a partial
  specialisation has no account of the substitution, which the front end gives
  for a value. Such a file is accepted by its outcome: every mode publishes the
  right image, and `slip verify` alone answers `not_verified`
  (`verify_wrong_images/reflections.rs`);
- declarations of a function or a variable with C language linkage in two
  namespaces declare one entity ([dcl.link]). Clang and the front end follow
  that, g++ tells them apart. Where no reflection of the entity is in the
  recorded part, every mode publishes the image, and with g++ it can mean
  something else when the destination declares a `cv` too: the program returns
  50 for 7. That is so for the array bound `a[^^cv == ^^::cv ? 7 : 50]` with g++
  16.1, and without any reflection for `Q<&cv>` with a specialisation for
  `&::cv`, with g++ 13.3, 14.2 and 16.1 (what g++ 13.3 or 14.2 builds without
  optimisation does not assemble). Both were published before WP-772 too. Since
  WP-772 it is also so for a reflection of a type, a member or a specialisation
  that has the address of `cv`, or a reference to it, as a template argument,
  with g++ 16.1: `^^X<&cv>`, `^^X<&cv>::s`, `^^vt<&cv>` of a variable template
  and `^^ft<&cv>` of a function template, as in `Q<^^X<&cv>>` with a
  specialisation for `^^X<&::cv>`. (For `Q<^^ft<&cv>>` g++ 16.1 does not compile
  the image.) The engine and the ladders refused these images while such a
  reflection had no digest. No recorded part shows the difference, so the judge
  that compiles both images with g++ and compares the code must hold these
  programs back
  (`known_limit_g_plus_plus_tells_two_declarations_of_a_c_function_apart`).

The summary never leaves such a reader out. `publication.unverified` counts
them, also in a round whose image is not published. In the last round
`publication.published_not_verified` has one row for each whose image the run
published, which is each that reads a file of the final edit; the run's last
lines name the same ones. In every other round the member is empty. A row has
the reader (`observer`, `main`), the `reasons` it is not accepted by itself
(`verify.md` §7.1), its `findings` by kind, listed or not, and the `causes` of
its listed findings that have one (`verify.md` §4 step 5) with their number. A row of
`publication.rejected` has the same members. The gate also
repairs [ownership and ordinary spelling refutations](landed/migrate/WP-477.md),
and pins a mover that a stale row names (the image splits that entity),
even when every reader accepts independently. Verify accepts a dropped
pair by outcome only under `verify.md` §4 step 5 R1 (WP-492). Outside that
tier the gate keeps its separate WP-255 test. Kiln's directive witnesses
separate the planner's designed dropped nomination (WP-361's directive kept
without its pair) from one that changes a lookup. A dropped nomination is
one using-directive whose post-image reading names only a part of its
namespace (`verify.md` §2.1): its removed pre-image key and added
post-image key, paired by scope and nominee (`verify.md` §4 step 5 R1).
Its findings are *cleared* when Kiln's answer for every post-image
directive of the key is exact and has no witness reaching a moved
declaration (an owned entity whose key a declared rule made): nothing in
the reader looks a moved declaration up through it.
Outside the outcome tier a reader whose only definite findings are cleared
nominations is unverified. Outside the strict rollback above, and without
[site ladders](landed/migrate/WP-477.md), it may be published and is counted as
`nomination_only` (`verify.md` §7.1 `nominations_clear`). Every other
nomination is rejected like any other finding: a directive whose nominee
changed (a removed and an added directive of two nominees), a namespace alias that `verify.md` §4 step 5
R1 does not accept, a directive with witnesses
reaching a moved declaration, and one Kiln cannot answer exactly
(`revisit7/s2`..`s9`). For each rejected reader, in order:

1. The edits whose applied spans hold one of its primary error points name the
   subjects to pin, except those already pinned or staying. For a parsed
   mismatch, a failed ordinary spelling with a recorded answering key in
   the bound post-image also supplies such a point. When no point identifies
   a subject, intersect the definite finding keys with subjects of edits in
   files the reader read. These repairs use an existing rejection. Missing
   coverage or a displayed source location alone supplies no such evidence.
2. With no such subject, a reader whose listed definite findings name a unit
   holding a name P0 kept past a bringer (§11.3, WP-264), not yet a bringer
   holder, makes that unit one. The next round walks its names as WP-398
   did: the name is spelled first, and only a refused spelling pins the
   bringer, through its refusal.
3. With no subject left, the reader is frozen with cause `verify_rejected`:
   its shards are read as unparsed and the bounded rollback above protects
   all of its inputs.
4. A reader that is frozen and still rejected was broken through a file it
   shares: the subjects of every edit in the files it read are pinned.
5. In the last round, a reader not yet frozen is frozen instead of pinned.

A gate pin for an active reader is a trial. If the next check still rejects
that reader, withdraw the trial before freezing the reader. A key also
needed by a repaired reader or an already frozen reader remains pinned.
The gate records the withdrawn keys in `pins_withdrawn`. The earlier
`pins_added` counts and pin explanations remain historical, while the
round's `pins_total` counts the keys still in force.

Verify reads a reader against its unruled pre-image map. A reader with no
usable pre-image (its pre-image map job published no shard, as on a failure,
crash or timeout, or its map is not `ok`, as for a unit that never parses, or
it read other inputs than the round's map) cannot be read. Before any other
reader is checked, it is frozen with cause `pre_image_unavailable`, so it
claims nothing and its own unvouched files keep their text, and it is listed
under `no_pre_image`. This holds too for a reader frozen earlier for a failed
round map: that freeze keeps its unvouched files, but it is mapped every round
and a recovered map contributes claims unless the gate or a bounded rollback
has also withheld it. Verify reads the image only when every
reader without a pre-image is withheld, and the image publishes only when
verify read it, rejected no reader and found no outstanding ownership
or ordinary spelling refutation. The gate decides before and after verify. Every other reader is checked as above. A reader that cannot be
frozen (no main file) leaves no repair. The gate never publishes a reader it
did not check, and one such reader does not withhold the rest.

Each such round extends the round bound by one. Pins, freezes and bringer
holders only grow, so the loop ends. When no repair is left, the run stops
`verify_rejected` and withholds the whole edit set; this is the last resort. The round's
`publication` object reports `checked`, `verify_round`, `rejected` (observer,
main file, `reasons`, `findings` and `causes`), `no_pre_image` (observer and
main file), `nomination_only`, `unverified`, `published_not_verified` (the
members of `rejected`), `pins_added`, `pins_withdrawn`,
`frozen_added` and `holders_added` (WP-264). If a rejected reader lists a
`side_effect_unplaced` finding, `unplaced` has a row for each: observer, main
file, `finding`, the `name` of what the effect is on and its `cause`. The judge's accepted image (WP-438) is read the same way
before it is published. One with a rejected reader is repaired by the same
steps, and its judged sites are deferred, not pinned, so the next judge pass
offers them again over the repaired basis; when no repair is left, the
judged image is dropped and its sites are pinned as before. The gate's
verify passes share the judge's internal round numbers but are not spent
from `--judge-rounds`. A rooted (`::`-led) respelling of a function or
variable declarator-id is written only with Kiln's exact-site proof (§11.5,
WP-252), since a new leading `::` can continue the nested-name of the type
before it (`Expected<T> ::ns::f()`); the gate contains any other image that
does not parse.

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
  `refuse(macro_body)`, `refuse(unkeyed_unit)` (`Reason::UnkeyedUnit = 26`)
  or `refuse(stay_not_honoured)` (`Reason::StayNotHonoured = 31`, rule H-F,
  §4.4; WP-252: 30 is reserved, so the reason is 31, not the 30 design
  195-Ka named) at the opening's anchor with its basis pins (every pin registered in
  `edits.subjects`). If every block-level refusal of the opening has an empty
  pin set, the basis is broken (§4.4: a refusal pins something) and the map
  fails (WP-193 fix round 2, SF-B3).
- **Multi-component `--to` openings (`Reason::NestedOpening = 25`, WB3, WC3)**:
  from WP-193 package K1 such a rule is refused before any edit (`to_tail`,
  §4.6) and `nested_opening` is no longer produced; what follows is the rule
  of fix rounds 2 to 9, kept for older blobs. When the replaced tail has more than one component (`--to acme::v2`),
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
    SF-C1)**: from WP-193 package K1 a comparison of entity flags, and from
    WP-298 of Kiln's per-opening written-`inline` record. The renamed opening
    writes the one component of `rule.to` past the parent of `rule.from` (a
    longer tail is refused at the rule, `to_tail`, §4.6), and declares
    `rule.to` written as it is; the first declaration of a namespace decides
    whether it is inline. The opening is refused `inline_mismatch` with its
    movers as the pins when either holds:
    - the root is inline (Kiln's entity flag) and some declaration of the
      root in this translation unit (owned, read-only, kept or in a
      dependency) is not written `inline`
      (`slip_kiln::openings::written_inline`, Kiln's `Ast::written_inline`,
      `kiln/spec/ast.md` §19.4, WP-3850), or has no Kiln record (fails
      closed): renaming this opening could leave that declaration the first
      of `rule.from`, or make this one the first of `rule.to`. A non-inline
      root's openings are never written `inline` (Kiln rejects `inline` on an
      extension of a non-inline namespace, "non-inline namespace cannot be
      reopened as inline"). This is sufficient, not exact: a root renamed
      whole keeps its openings' order and is refused too (IN-1, WP-299,
      decides the split from the basis);
    - root extension 32 (§4.6) records some observer seeing `rule.to` itself
      with the other inline-ness, in either direction and in any file (a
      read-only dependency included). (The parent prefixes are not written
      by the opening.)
    The opening's text is not read. (Fix rounds 2 to 9 read it, from the
    opening's first token to its name across macro bodies and inclusions;
    WA-I1 and WA-J1 showed runs that reader misjoined, and the reader was
    deleted. From WP-193 package K1 to WP-298 a declaration of an inline
    root that is not its first was refused `inline_unknown` (29, now
    reserved), cause `kiln/written-inline`, because Kiln recorded no
    written-inline bit per opening.)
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
  units, and `using enum` has no unit key: none is ever pinned, nor is a
  shadow a `using enum` introduces (WP-580).
- **No user CLI caller before WP-194 (N-D2):** `plan_unit` must not get a user
  CLI caller until WP-194's wraps land. Until WP-252 a `Mixed` block was renamed
  whole (the rename half of M3), which moved a closure holder WP-175 ties to a
  stayer (`d6-closure-holder`: the image did not compile). From WP-252 to
  WP-300 the fold folded with `Wraps::Unwired` and rule H-F (§4.4) refused
  every `Mixed` root `stay_not_honoured`. From WP-300 the fold folds `Wired`:
  a `Mixed` root every stayer of which lies in a run is renamed and its runs
  are wrapped (§9.2); any other `Mixed` root refuses, by H-F at the fold or by
  §9.2's one refusal at map, so no stayer is ever renamed.
  **One harness exception (WP-272):** the hidden subcommand `slip migrate run`
  is permitted strictly for the migration harness (`cargo xtask corpus migrate`,
  `spec/harness.md` §6.6). It does not appear in `--help`, never accepts
  `--write`, and refuses to start unless `SLIP_HARNESS=1` is set in the
  environment (with an error naming N-D2). Users still have no CLI caller for
  migration planning until WP-194 / K6b.
- **Run-level closure check (`closure_gap`):** after the round-0 survey and
  before any fold or patch is emitted, `slip migrate run` walks every
  directory listed in `--owned` and checks every owned code file (excluding
  non-code build/doc/assembly/metadata artifacts such as `CMakeLists.txt`,
  `*.cmake`, `*.in`, `*.md`, `*.txt`, `*.S`, `*.asm`, dotfiles, and
  extensionless metadata) against the union of Kiln's per-unit input records
  (`shard.inputs` plus each selected observer's main file, compared by
  `real_path`). `--readonly` does not escape this check: an unread defining
  file under an owned root would still go out of sync with moved headers.
  Unread owned files are partitioned into three sets:
  1. Files matched by `--unobserved <path>` (configurations outside the
     compile database's claim, e.g. `lib/Support/Windows` on Linux): left
     untouched and recorded in `summary.json` (`unobserved_files`,
     `unobserved_count`) and on the harness curve line (`unobserved=<n>`).
     Exception: the main file of any observer or excluded entry in the
     compilation database (resolved against its entry's directory via
     `real_path`, excluding `MissingFile` entries) belongs to an observed
     configuration and cannot be waived as unobserved; it falls through to
     item 3 and refuses.
  2. Unread owned headers (`.h`, `.hh`, `.hpp`, `.hxx`, `.h++`, `.H`, `.def`)
     not under `--unobserved`: counted and listed in `summary.json`
     (`unread_owned_headers`, `unread_owned_headers_count`), without refusing
     the run.
  3. Any other unread owned file (`.cpp`, `.cc`, `.c`, `.inc`, etc.):
     `slip migrate run` fails closed with exit status 2 (`USAGE`), prints
     `slip: migrate run: closure_gap: <n> owned file(s) read by no unit of the run:`
     followed by up to 50 sorted paths (and `... and <k> more` when truncated)
     to stderr, and emits no patch. To resolve the refusal, compile/read the
     missing files in the run, narrow `--owned`, or declare configurations
     outside the claim with `--unobserved`.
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
  checked. (a) and (b) are unreachable for a member-level refusal over one
  stayer of the root: H-F refuses the root while a span lacks cover or a
  certified enclosing span still contains movers (§4.4). They stay reachable
  for a member-level refusal that
  disagrees across views (`include_split` of a header whose nested opening one
  observer reads under the root and another under a different path, so the
  unit is a stayer in neither of this root's views): that root is `AllMovers`
  and renamed, and the run fails closed (WP-252 handback, deviation 3;
  `sf_b2_nested_opening_read_under_two_views_fails_closed`).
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
  name token exactly as M1, and wraps its runs (§9.2) in the same plan. A root
  refused by H-F at the fold, or by §9.2's refusal in this observer, gets no
  rename and no half (RA). Under `Wraps::Unwired` (tests only) every `Mixed`
  root carries the fold's `stay_not_honoured` refusal, so it is refused,
  never renamed.
- **M5 and M6**: out-of-line declarations at another scope (`void
  legacy::C::f() {}` at global scope) receive no block wrap or block rename
  (their qualifier is rewritten by R3 / M4-R1a). Directives, using-declarations,
  using-directives, namespace aliases, unnamed namespaces, and `extern "C"`
  linkage specifications inside a renamed opening move with it as bytes.
- **H-M on rebuilt root openings (WP-254, OWN-G3; design 254r2 §2.3)**:
  `plan_blocks` matches every root `--from` opening on the one opening class
  of §4.3 S1g, the same the ownership fact reads, and on nothing else (no
  file-class test of its own): `Foreign` is not planned, `Owned(·)` is the
  owned path, and a `RebuiltRoot` (a rebuilt-spelled name token, or an
  opening that lies in a rebuilt file; never edited, so its side is fixed to
  `S`) is checked, not planned. One class means an opening cannot be in the
  plan's rebuilt set and outside the fact's. The units H-M judges are
  exactly the units the ownership fact records for a rebuilt root: one
  enumerator (`rebuilt_root_units`, design 254r2 R4; WP-254 T-B2), never a
  walk of its own. They include every kind that enumerator gives: a member's
  namespace-scope unit, an anonymous union's object, a content-keyed unit (a
  using-directive, `static_assert`, `asm`, a `consteval` block, a `using
  enum`), and a using-declaration's or `using enum`'s using-shadows; plus a
  friend-first entity tied to a judged unit. If any owned one of them is not in
  the stay set (`!basis.is_stay`, a TU-local unit by its `local_unit_key`),
  the map fails closed with `h_violation: broken plan: rebuilt root opening …`
  so a mover left in an unedited generated opening can never pass. A unit of
  a rebuilt root that the enumerator cannot key (an indeterminate key, or an
  anonymous union's object, a content-keyed unit or a using-shadow whose key
  cannot be formed) is one H-M cannot judge: it is never skipped, and when no
  opening has a mover the map fails closed with `h_unjudged: broken plan:
  rebuilt root opening … holds N unit(s) H-M cannot judge: <unit> (<cause>)`.
  Text that is no unit keyed by name and has no content key is not a unit.
  Non-owned declarations in a rebuilt file (such as `extern "C"` per
  `verify.md` §2.1) are excluded, as the fact excludes them (P1).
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

### 9.2 Wraps: the plain wrap (W1; design 194r §2.2 to §2.6, WP-300)

For a `Mixed` root opening the basis leaves to the map (no refusal; every
stayer of its subtree in a run, §4.4), the map renames the root (M3) and
writes two **halves** around every run of the root's subtree, or refuses the
root once. The runs and the pin set come from the basis: the root's
`RootMoverSet` in file extension 41 (§4.4) lists the blocks with runs and
the root's subtree movers. The map fails closed, with an error and no
refusal, when the row is missing or malformed, when it lists a block with no
decision or no run, and when its movers are empty:

```
wrap_pins_empty: the root movers of <path>+<open_offset> are empty; the one wrap refusal must pin something (design 194r §2.6, never `pin none`)
```

**The certificate.** For each listed block `o` (in this observer: the
innermost opening that starts at the block's `open_offset`) and each of its
runs, in order, stopping at the first failure:

- **P-open**: the chain from the root to `o` is plain
  (`slip_kiln::openings::plain_chain`, design 194r §2.2): each opening has
  Kiln's `NamespaceDef`, no `inline` (written or the entity's), no
  attribute, nothing in its header outside its file, a keyword and braces at
  file locations of one inclusion instance of one file, and a
  namespace or the translation unit as **immediate** lexical parent. A
  linkage specification or `export` block further out is not P-open's: P-place
  refuses it (`inside_linkage_or_export`). A comment, a line splice or a
  digraph in a header does not matter: no header is copied. The root is named.
  An unnamed component reopens as `namespace {` and requires Kiln's in-place
  split session to admit the exact set of projected cuts.
- **P-name**: no macro of the unit (`PpRecord::defs()`, anywhere in the
  unit; a record gap is a failure) is named `namespace`, a component name a
  half writes, or the `--from` and `--to` root components
  (`openings::macro_clear`). (A macro named the `--to` component is also the
  fold's `to_ambiguous`, §4.6, which refuses first.)
- **P-place**: Kiln certifies a paste at the run's `lo` and at its `hi`
  (`Unit::placement_admissible`), both in `o`; the run's first row is the
  first member after the paste at `lo` and its last row the last member
  before the paste at `hi`. The bound guards are the declaration's file tokens
  or the invocation's outer file tokens. A directive envelope instead binds
  its leading half to the first `#` and its trailing half to the last token of
  the last directive. The map repeats the PP and placement checks for both
  cuts in this observer.
- **P-cond**: every conditional directive of the run (`PpRecord::conds_in`
  over the run's span) has its whole chain, opener to `#endif`, inside the
  run.
- **P-row**: the observer's own members of a root's segments are the
  basis' (rule H-M of §11.2 over `RootSegments`, the tiling of the root body
  by the runs); a failure is a map **error**, never a refusal.

**Placement assumptions.** A closed-world corpus target may opt into
`--placement-assumptions` for its complete compilation database. Placement
assumptions are enabled only when the plan is closed-world, has at least one
observer, every observer is selected, every observer's round-0 survey status is
`Ok`, and no excluded database entry leaves the placement population incomplete
under the per-entry predicate (`excluded_entry_makes_population_incomplete`).
For each excluded command, a survey worker asks Kiln to preprocess it
without parsing. A missing, refused, cut or incomplete record leaves the
population incomplete for the entire run. This includes an unresolved skipped
inclusion or a partial condition read. A resolved negative lookup supplies
evidence of absence. The language comes from Kiln's driver.

A complete record narrows the assumptions by file and macro. The command's
main file, entered files, consulted files, successful lookups (including
`__has_include`) and resolved skipped inclusions all count. At any such
owned file, a direct or session cut must hold without assumptions. No
observed-unit cut (A8) or conditional arm (A6, including a macro neutrality
waiver) in the file can close. No external-macro waiver (A5) can close for
a name this command tests or expands and an owned file defines. A name
tested while undefined, or supplied from the command line, still matches.
The definition census uses the selected commands' preprocessing records,
including their recorded skipped definitions, plus the actual defining
file of each excluded read. Headers no command enters supply no invented
definitions. Other cuts and names keep the ordinary closure rules.

`assumptions.excluded` lists each excluded entry by path and class. The
text report repeats these entries after the migration line. Complete entries
name the stored record, with `clear` for no ties or `touches_run` listing
the withheld files and macro names with their defining files. Entries classed
`not_preprocessable` or `incomplete` include their reason. Excluded entries
never become semantic observers or receive edits.

When enabled, the migration report line reads
`assumptions=on(withheld <n> files, <n> macros)`. These counts are the
distinct owned paths and macro names withheld across all entries, including
zero when none are tied. When `--placement-assumptions` is requested but
disabled, `slip migrate run` emits a single diagnostic on stderr at the
point of decision naming every disabling cause (each excluded entry's path and
language/reason, the number of unselected observers, each round-0 failure, and
any missing closed-world premise or empty plan), records the same list under
`assumptions.disabled_by` (`[{kind, path, reason}]`) alongside
`assumptions.requested` and `assumptions.enabled` in `summary.json`, and prints
`assumptions=off(<n> excluded, <n> unselected, <n> failed)`
on the migration report line. When `--placement-assumptions` is not requested,
no diagnostic is emitted. Before
the first fold, a provisional survey discovers the placement assumptions
needed by member and envelope facts. The fold uses a survey that re-extracts
those facts under the closed policy. Every planning map uses that same fixed
policy and input digests when it re-extracts facts for the basis check.
Each round separately discovers placement assumptions for edits under the
projected basis. A5 is available only for names Kiln proves
head-neutral in every compile command, and the same allowlist controls
direct placement and requalification. A command's neutrality proof may
waive an inactive include under A6 with a known site. For this closure,
Slip enables Kiln's `pp_record_resolve_skipped` so Kiln can identify a
skipped literal include whose target the same command already entered.
An active reader still needs its own neutrality proof for that name. The publishing map
rechecks the same observer and site receipts for the allowed names.

Discovery may provisionally use an unknown A5 dependency or a name the
database later rejects. In that case, for both survey facts and each
round's edits, Slip asks Kiln again for the affected commands with the
allowed names fixed and A6 enabled. The new per-command cut evidence
replaces that command's preliminary answers. This pass cannot add names,
publish edits or supply facts to the fold. Any newly requested arms are checked against **every** command on the same
inputs before publication. Missing or changed evidence stops the run. A6 is
available at a physical cut only if, for every command, Slip's preprocessor-arm
derivation (`observed_arms::inactive`) shows the waived arm inactive or that
command independently certifies the same cut under the allowed A5 names. A
command that reads a waived arm and cannot certify the cut prevents use of the
waiver. An unknown set cannot be closed. On the publishing map, Kiln enforces
the fixed A5 allowlist through `PlacementOptions` (`Allowlist` policy) on the
same inputs, while Slip (`placement_checks::admit`) checks each answer's waived
A6 arms against the closed arm set for that cut key. The summary records allowed
and refused A5 names, the A6 sites waived by each command's macro-neutrality
proof, and closed and refused A6 arms and cuts for placement.

The same opt-in also asks Kiln's observed-unit scope (A8,
`PlacementOptions::with_observed_unit_scope`) for a cut, and the database
closes it by Kiln's agreement rule. A8 is a per-command claim: Kiln's verdict
on steps 1 to 6 in that command, with the step-7 findings waived and a scope
witness (the file's content identity, the offset and the enclosing
openings). Discovery asks both fleet scope and A8 for every direct cut and
records each A8 witness. It also records the cuts of each edit as a group: a
wrap's leading cut and run cuts, and the observations of a requalification
session (`RequalSession::observed_placements`). A cut is an A8 candidate
when some command admitted it on A8 and either refused it on fleet scope or
admitted it only on A5 or A6 assumptions; every cut of a group with a
candidate is one. The check pass asks Kiln's `position_liveness` for every
candidate in every command, and the report closes a candidate when C1 the
database is the configuration set (the closed-world opt-in, every command
selected and parsed), C2 every command answered (no answer, a record gap,
an ambiguous buffer, precompiled input or changed content is a refusal,
never "not live"), C3 only Kiln's liveness decides which commands carry the
obligation, and C4 every command in which the position is live in some
entered instance admitted it on A8 with the one witness, which also names
the file's content. A group closes when all its cuts close and, in every
command, all of them are live in the same entered instances (C5). The
published plan uses fleet scope first, as before. Where fleet scope refuses
a direct cut, an A8 answer is admitted only with the closed witness, and a
wrap that used one only when its group closed. A requalification session is
built on fleet scope first; where it is refused or not certified, it is
built on A8 and admitted only when every observation closed with the
session's witness and the session's group closed. An A8 session's own
assumption sets are empty, so it is never certified by them. For each
admitted A8 cut Slip asks Kiln's step-7 report under A8
(`placement_hazards`): a blocking finding refuses the cut, and each waived
finding becomes a record, with Kiln's observed part of it as Kiln states it
(`PlacementHazard::observed`: the raising site's order to the cut, the
obligation, `ChainState`, `IncludeState` or `Agreement`, and whether fleet
scope would refuse on it). A waived finding without that part refuses the
cut. A record names no command: the instances it involves (Kiln's instance
keys, whose include paths start in each command's own main file) are kept
apart, so one finding read by many commands is one record. The run writes
each planning round's records to `placement-hazards.N` in the store (`N` 0
for the survey), one line each with its cut, command and instance counts,
then each command's instances in them, streamed one command at a time. The
summary's `assumptions.a8` gives the closed and refused cuts with reasons,
the closed and refused groups, the number of records and their bytes, and
at most 64 records (those read by the most commands), with the number left
out. Beside it, the refusal-chain census (`requal-chains.N`,
`spec/harness.md` §6.6) records, per refused site, what each later
requalification step answers as if the earlier refusal had admitted, and
changes no decision.

An observer that does not read the run's file writes nothing for it. An
observer that reads the file but has no opening at the block (a group it
skips) fails P-place there.

**The halves.** For a run in `o` with plain chain `c_0` (the root) … `c_n =
o`, written with brace openings `b_0 … b_k` (a nested-name opening is one
brace for all its components), the leading half, inserted before the run's
first token at `run.lo`, is `}` (k+1 times) then, per brace opening
outermost first, ` namespace <names> {`, with the root component spelled
`--from`'s; the trailing half, inserted after the run's last token at
`run.hi`, is the same with the root component spelled `--to`'s. `<names>`
are the components' AST names joined by `::` (identifiers, never the
source's spelling). Unnamed components use a separate `namespace {` brace.
Each half is an `insert` claim (`spec/edits.md`), tier
0, with the run's bound token, whose subjects are the root's movers; the
apply puts each half on its own line. A run at the very start or end of an
opening still gets both halves (W1 has no M4 omission): the image can hold
an empty `namespace acme { }`, correct and untidy. A comment directly above
a run's first stayer stays above the leading half.

**The one refusal.** Any failed premise refuses the root once:
`stay_not_honoured` at the root's anchor, pinning the root's movers from
extension 41 (the basis' movers over every observer, never this observer's;
equal in every observer, so one stay set cures every observer in one round),
and this observer writes nothing else of the root: no rename and no half
(RA). The refusal claim carries one **cause note**:

| Note | Premise |
|---|---|
| `not_plain:<why>` | P-open (`inline`, `attrs`, `not_spelled`, `anonymous`, `macro_brace`, `split`, `parent`, `no_record`) |
| `macro_name:<name>` | P-name |
| `placement:<reason>` | P-place: Kiln's reason (`not_in_unit`, `not_editable`, `multiple_instances`, `outside_include_guard`, `skipped_group`, `inside_macro_invocation`, `inside_directive`, `inside_comment`, `not_member_boundary`, `inside_linkage_or_export`, `opening_spans_files`, `unknown_text`, `no_record`) |
| `placement:opening_mismatch` | P-place: the paste is admissible in another opening than `o`, or this observer has no opening at the block |
| `placement:arms_unclosed` | P-place: Kiln admitted the cut on observed arms (A6) that the database has not closed for its key (§9.2); a `placement:<reason>` of Kiln's list is Kiln's own answer |
| `placement:observed_group` | P-place: a cut of the wrap was admitted on A8 and the database did not close the wrap's cuts as one edit (§9.2, C5) |
| `placement:bound_token` | P-place: the run's cut has no adjacent token guard |
| `anonymous_projection:<reason>` | Kiln's split session refused the cuts for an unnamed namespace component |
| `cond_imbalance` | P-cond |

Design 09 §5.3's wrap reasons are these notes. The edit set's refusals carry
no notes, so the map also writes each one as a `note` report at the root's
anchor, with the message `stay_not_honoured: <note>`; the census counts them
by note (`wrap_causes`, `spec/harness.md` §6.6). A refusal by the fold (H-F,
§4.4) has no cause note.

Counters (registered per `spec/model.md` §8; written only when nonzero, so a
unit with no `Mixed` root keeps the counters it had); `m4.m1a.refused` counts
the refusal too (§9.1):

| Counter | Definition |
|---|---|
| `m4.w1.wraps` | Runs this observer wrapped |
| `m4.w1.insertions` | Halves written (two per wrapped run) |
| `m4.w1.refused` | Roots this observer refused by the one wrap refusal |

## 10. `slip migrate survey` and the survey report (M4-S0, WP-192)

### 10.1 Subcommand and flags

```
slip migrate survey (--db <path> | --db <name>=<path>)… | --plan <id-or-path>
     --owned <path>… [--readonly <path>…] [--rebuilt <path>…]
     [--unlisted-readonly]
     --from <namespace> --to <namespace> [--policy <file>]
     [--store <dir>] [--relative-to <dir>] [--format text|json]
     [--only <substring>…] [--limit <n>] [-j <n>]
```

`slip migrate survey` runs **round 0 alone**:

1. Parses `--from` and `--to` (`MigrateRule::parse`, status 2 on invalid names)
   and, when `--policy` is given, parses the policy file before opening the
   store or parsing any observer (status 3, `slip: policy: <trimmed-line>: unknown entry`).
2. Builds or loads the plan and decides whether round 0 can be reused (WP-254
   fix round 3, design 254r2 §1). **A shard carries its own key**, written by
   its producer in the same publish: the store address and header (plan,
   observer, phase, round), section 40 `facts.rule`, `inputs` and `negatives`,
   and section 65 `made_by` (`model.md` §8.13: the image the worker ran and the
   `Ownership` blob its job carried). The coordinator's key is `(plan_id, rule,
   files_id, tool)`, `tool` the content digest of its own running image. **The
   reuse rule R** (`survey_key::valid`, the only reuse check): a stored shard is
   valid iff
   1. it decodes and names this observer, phase `map`, round 0;
   2. `outcome.status == Ok` and `outcome.errors == 0`;
   3. `made_by` is present and `made_by.tool == tool`;
   4. `facts` is present and `facts.rule == rule`;
   5. `made_by.files == files_id`;
   6. `digests` is present, and every blob of `facts.blobs` is in the store;
   7. every `inputs` entry has its recorded size and content on disk, and every
      `negatives` path is still absent.

   When every selected observer's shard is valid, round 0 is reused and not
   re-parsed (raw facts never depend on the policy or stay set, so editing
   `--policy` and re-running reuses them); otherwise every selected observer
   is mapped (all or nothing), and stderr names the number of stale
   observers. **The read gate:** the census and the fold open a shard only
   through `KeyedShards`, which holds one expected content id per selected
   observer (the one R accepted, or after a map the observer's last shard in
   this run's record, then checked by conditions 1 and 3 to 5; one whose status
   is not `ok` carries no `facts` and is checked by condition 1 only, so the
   census keeps its status) and gives no
   bytes whose content id differs: a shard this run did not write and R did not
   accept is never read, whatever an interrupted, failed or partial map left at
   its address. A mapped shard whose `made_by.tool` differs from the
   coordinator's fails the run (`workers ran another slip binary`). There is
   no store-level record, epoch or override: `survey.<plan>.meta` is neither
   read nor written (a store that has one loses it, by its exact path).
3. Otherwise runs `Phase::Map` round 0 in parallel workers, extracting raw facts
   (`1..=6`, `16..=29`, `32` and `33`) in the same closure as the semantic digest walk,
   publishing content-addressed `FactBlob`s, and writing shard section 40
   (`facts`) plus the survey counters:
   - `m4.s0.fact_bytes`: total encoded payload bytes of fact kinds `16..=28`
     emitted for the observer,
   - `m4.s0.directive_table_passes`: number of passes made to build the TU's
     directive table (always `1`),
   - `m4.survey.owned_refs_bytes`: total encoded payload bytes of kind `29`
     emitted for the observer,
   - `m4.survey.udir_witness.exact` and `m4.survey.udir_witness.unknown`: the
     directives kind 21 records by Kiln's witness answer, and
     `m4.survey.udir_witness.gap.<reason>`: the unknown ones by each reason of
     Kiln's gaps (WP-255; each only when not 0).
4. Streams round-0 shards to write `<store>/census.json` (`format: "slip.census.v1"`,
   matching WP-166, plus `udir_witness`: the `m4.survey.udir_witness.*` counters
   summed over observers, by the name after that prefix; WP-255), folds raw facts with `SurveyCollector` (passing
   `Derived::Unwired`) into `<store>/basis.0`
   (failing with status 3 on any unlisted declaring file under `--from` — a
   file in none of `--owned`, `--readonly`, or `--rebuilt` that declares an
   entity under `--from`, naming the **spelling file** of a macro-made
   declaration as well as any unlisted expansion file, unless
   `--unlisted-readonly` is given [WP-254, OWN-G2 / N3; which file *binds* a
   declaration to `--from` is the binding rule of §2.2 bit 5 and §4.3 S1g, not
   this list] — or with
   `slip: policy: <directive> <target> names no entity`
   if any policy entry matches nothing), scans owned roots on disk for C/C++
   files no observer read, and prints the 12-section report to stdout. The fold
   records `m4.fold.generated_held` (count of `S1g` units) and
   `m4.fold.unlisted_root_files` (count of unlisted declaring files). A
   non-clean census (indeterminate keys or unparsed observers) still prints the
   diagnostic report and exits 0 (N6).
5. Content-key collisions (§2.2 kind 3, review 243 SF-2). When round 0 has no
   block refusal, a collision fails the fold, and the survey with it (status 3,
   `slip: fold: content_key_split: …`). When round 0 has a block refusal (as on
   any large tree), the fold records the collisions it reads there as
   provisional (`FoldOutput::provisional_collisions`) and the survey reports
   them as one line of the report's notes (text `notes:`, JSON `notes`), not as
   an error, and its exit status is unchanged:
   `content_key_split provisional: <count> in a refused round (not an error;
   read again once its refusals' pins are added): unit <id> stays at
   <file>@<offset> and moves at <file>@<offset>; …`, naming the first 5
   collisions in id order (files relative to `--relative-to`), then `; and <n>
   more` when there are more. A provisional collision may vanish once the
   refusals' pins are added, or remain and fail the first round with no block
   refusal; design 232r §5.4's CS-1 trigger counts them.

### 10.2 Report sections and JSON format (`slip.survey.v1`)

The report prints 12 sections in fixed order and headings (`09` §11.1):

| # | Heading | JSON key | Status in M4-S0 |
|---|---|---|---|
| 1 | `## 1. closure` | `closure` | complete (read-only users of movers + owned files entered only via read-only) |
| 2 | `## 2. stay set` | `stay_set` | S1, S1g (`s1g_generated`, `s1g_list`), S2, S3, S6, S7 complete; S4 prints `pending M4-R2` (JSON includes `s4_list`), S5 prints `pending WP-196` (JSON includes `s5_list`; SF4) |
| 3 | `## 3. declared, never defined` | `declared_never_defined` | complete (S2 functions/variables + unimplemented classes) |
| 4 | `## 4. collisions` | `collisions` | `pending M4-R1b` |
| 5 | `## 5. macro audit` | `macro_audit` | complete (owned macros with `estimated_vote` status in text and JSON — SF5, crossing macros, read-only macros naming owned entities) |
| 6 | `## 6. generated` | `generated` | complete (`fragment`, `requalify`, `opens_root` for `--rebuilt` files; `held until derived edits (S1g)` list [JSON top-level `generated_held`]; and unlisted declaring files under `--from` when `--unlisted-readonly` is set [JSON top-level `unlisted_root_files`], WP-254) |
| 7 | `## 7. uncovered` | `uncovered` | complete (per-file intersection across observers, directory byte/range totals, raw-token affected identifiers, unread owned files on disk) |
| 8 | `## 8. strings, RTTI, symbols` | `strings_rtti_symbols` | complete (`string_literal`, `typeid_name`, `pretty_function`, `symbol_lookup`) |
| 9 | `## 9. operator bridges` | `operator_bridges` | complete (owned `--from` enums used with staying dependency operators + suggested `using` bridge; lists both movers [`enum <name>: <ops>`, JSON `held_by_adl: false`] and enums whose **only** fold stay reason is `StayReason::S4Adl` [`enum <name> (held by ADL): <ops>`, JSON `held_by_adl: true`], since a pre-image bridge would let an `S4Adl`-only enum move, while enums with `S4Adl` plus any other stay reason are omitted because a bridge alone would not free them [WP-234 Ruling #3]; an operator use with a staying callee whose associated set is unknown, which may hold a moving enum, is listed once per operator and file as `operator, file: set unknown, check by hand` under `unknown: N uses`, JSON `unknown: [{operator, file}]`, never dropped: WP-192 re-check c, SF-c2) |
| 10 | `## 10. ADL watch list` | `adl_watch_list` | `pending WP-196` |
| 11 | `## 11. census` | `census` | complete (WP-166 census summary + `m4.s0.fact_bytes` and `m4.s0.directive_table_passes` totals in text and JSON; SF4) |
| 12 | `## 12. estimate` | `estimate` | complete (per-directory and total movers, stayers, rough `edits_expected` omitting R4 requalifications — N4, expected refusals) |

`--format json` emits a single deterministic JSON object with `"format": "slip.survey.v1"`,
`"from"`, `"to"`, `"basis"` (64-hex root digest), `"observers"`, and the 12 section
keys above. Both text and JSON outputs are byte-for-byte deterministic across `-j 1`
and `-j N`.

## 11. Requalification (design 195-K)

The requalification engine (`slip_refactor::relocate::requalify`; design
`docs/design/notes/195k-requalify-propose-then-judge.md`) decides, for every
written name of a translation unit, whether a migration leaves it as written or
respells it, and proposes the respelling that a parse of the edited unit then
judges. Package K1 (WP-248) specifies §11.1–§11.3 and computes them; it writes
no claim. K2 adds §11.4–§11.5 and §11.8–§11.11, K3 §11.6–§11.7.

Normative rules of this section:

- **RQ-1** π is read from the plan's claims; a unit with σ ≠ π fails the map.
- **RQ-2** Every row is in exactly one class of 11.3; there is no default.
- **RQ-3** (replaced by design 253r §2.6) P0 reads placements (π); the declarations on Kiln's recorded route of each walked component (the found declaration, using-shadows, using-directives, namespace aliases); and the written form of a directive's or alias's target. It computes no lookup set, decides for no declaration off the recorded route whether it is visible or hides another, and reads no overload. A reviewer who finds the walk reading a scope's contents, a declaration order or a candidate set reports emulation.
- **RQ-4** A side is taken from the found declaration, not from its entity.
- **RQ-14** (amended, 253r) The anchor is the first component that names neither a namespace nor a namespace alias (§11.1). The claim site is still the anchor's whole written name; the outcome is the name's. A row naming a namespace is never asked for a side.
- **RQ-15** P0 is the table of §11.3 over the walk W of §11.3. A component's placement is read on every component from the leader through the anchor, not at the anchor alone.
- **RQ-16** (amended, 253r2) A route that is not seen whole is `unseen`, with a cause (§11.3 causes): a record Kiln marks incomplete, ambiguous or fail-closed, two Kiln records that disagree, a missing record, a placement that parts from its view, a target that is not alive as written, an exposed step. `unseen` is never `keep`, never an edit, and is refused by K2.
- **RQ-17** `reroot` changes only the root's own components. `spell` writes the path of the view holding the *found* declaration. No outcome writes the path of a namespace the name was merely looked up in.
- **RQ-18** Contests compare the bytes an observer would write (§11.3 contests).
- **RQ-19** (C1, design 253r2 §2.1) P0 reads a route only from a Kiln record that Kiln's spec says is whole and gives a fail-closed state: a route set, or the first-path record. `using_directive(id)` is the innermost link only: evidence that a directive exists, to refuse and to cross-check the two records, never a path.
- **RQ-20** (C2) P0 walks the image only through declarations that stand in it byte for byte as written: a using-directive or alias, **wherever its target lies**, is trusted only when its own target name is alive as written (`denotes`, §11.1); a dead target is `unseen` (`alias_dead`), an unseen one `unseen` with its own cause.
- **RQ-21** (C3) One route is enough for an anchor; a step needs every route when its views can part: reached from `cur = M` and denoting a non-root namespace under the root (an exposed step, §11.1). Without an exhaustive route set there it is `unseen`.
- **RQ-22** (C4) A directive at `M` that denotes the `S` view moves the scope its nominated names appear in for unqualified lookup ([namespace.udir]/2): such a step is dead for an unqualified component (`Shift`). Qualified lookup is not affected.
- **RQ-23** (design 253r3 §2) P0's outcome for a written name is a function of the events of its own components' routes and of facts obtained by walking the written names of the see-through declarations on them (a namespace alias, a written using-directive, a using-shadow). No view, liveness or side is concluded from a resolved entity (`resolve_alias`, a target's namespace, `strip_shadow`, `first`, `entity`). The view changes only at the start, at the root's own name, at a found namespace outside the root, by `denotes`, and, on an argument-dependent route, at each entity that brings its namespace (WP-398: Kiln's ADL set, read as a record, not a resolved target; each bringer at its unit, as the members fact reads it). `rq_inv_rows_reads_no_resolved_target` and `rq_inv_dead_written_name_never_keeps` hold it.
- **RQ-24** (253r3 §4) A using-shadow on a route is trusted only when its using-declarator's own outcome keeps its entity: `keep`, or `reroot`/`spell` at a claim site (`carried`, §11.1). Otherwise the name is `unseen` (`shadow_dead`).
- **RQ-25** (253r3 §5) The side of a found declaration is θ (§11.2): its π when it is written in an opening of its own namespace, else the θ of the declaration it redeclares. π of a declaration written outside its namespace is never read as the side lookup finds it on.
- **RQ-26** (253r3 §6) A step whose alive routes leave different views is `unseen` (`step_disagree`); no proposal is built on it. The combination of a component's routes is the total table of §11.3.

### 11.1 Terms

- **Row.** One entry of Kiln's written-reference table (`WrittenRefs`, Kiln
  `spec/ast.md` §18): a name as written, with the declaration it denotes
  (`entity`), what lookup found when that differs (`found`), the declaration
  that holds it (`enclosing`, Kiln §18.3), the component to its left
  (`qualifier`), its syntactic role and how lookup found it (`how`). Rows are
  taken in `WrittenRefId` order. Kiln's token-less selections (§18.15) are not
  rows; they are counted (`m4.rq.token_less`).
- **Written name.** One qualifier chain of rows, from its leader to its
  terminal (the row no other row qualifies), linked by `qualifier` entry
  links (RQ-14). A Type row linked as a destructor companion (Kiln WP-4721)
  contributes the binding of the written destructor type. The primary row
  owns the spelling of their common qualifier. Walk the companion's
  recorded lexical or namespace-qualified lookup. A lexical lookup must
  keep finding the name as written. A qualified lookup with a separate
  anchor must agree with the primary qualifier's proposal. If the binding
  would require an independent spelling, refuse `spell_rejected`, with
  curing pins from its holder and found declarations, including the primary
  anchor for a qualifier disagreement. Kiln's injected-class and member
  finds carry no independent namespace binding. The name's text runs from
  the start of the terminal's qualifier
  (`::` when written) to the end of its last token (Kiln `qualified_lo` to
  `range.hi`); a row's own text is its prefix of the chain. An edit of a row
  covers its whole written name (R12). A row that two rows qualify (a fork),
  or a chain that never reaches a leader, fits no class (RQ-2): the work stops
  with `unclassified row (RQ-2): <why> at <file>+<offset>`, never a default
  (`rq_name_fork_is_unclassified`).
- **Component.** A row of a written name's chain. Its **lookup** is
  unqualified (the leader), global (`::` before the leader), in a namespace
  (the component before it denotes a namespace, by name or by alias), or in a
  class or enumeration. The walk W (§11.3) reads the first three.
- **Anchor** (RQ-14, amended by design 253r §2.1 and 253r2 §2.2). The first
  component of a written name, from the leader, with a found declaration
  (below) that is neither a namespace nor a namespace alias; a component that
  found nothing is an anchor. (A lookup that retains a namespace and an alias
  of it, Kiln K-g, is one step with two routes, which must agree.) Components before it are **prefix** rows, aliases included; after
  it **tail** rows. A name with no anchor ends in a namespace or an alias: its
  terminal's role must be `using-directive` or `ns-alias` (a target the fold
  decides), or its terminal is the operand of a `^^` (class N, Kiln
  `is_reflect_operand`, WP-802), else it fits no class (RQ-2).
- **Step.** A declaration on a component's route that is not its found
  declaration: a namespace alias (found as a prefix), a using-directive. The
  implicit directive of an unnamed namespace (Kiln `DeclFlags::IMPLICIT`) is
  transparent: the unnamed namespace has openings on both sides like any
  other, and its found member decides. Kiln's first-path record lists it
  (`udir_path` of `v` in 253r2's `un_pre.cpp` is `[legacy→x, x→(unnamed)]`,
  the second flagged `IMPLICIT`), and `using_directive(id)` may name it (Kiln
  K-j, to be documented in Kiln §18.16.4); neither makes it a written
  directive. Any other step is a declaration with a placement. A
  using-shadow is a see-through declaration too: it is a found declaration
  with a placement and a written name of its own, its using-declarator
  (`carried`, below). A component
  is a **step component** when its found declarations are namespaces or
  aliases (it is before the anchor, or a name with no anchor's terminal).
- **Exposed step** (design 253r2 §2.4). A step component whose found
  declaration is a non-root namespace under the root, or is a namespace alias
  (whatever it denotes: no rule reads its resolved target, RQ-23), and whose
  routes are not an
  exhaustive set: (a) an unqualified lookup with no route set (cause
  `step_multi`; Kiln K-g asks for the set), or (b) a `Qualified` set with a
  written using-directive step on some route (cause `step_paths`; Kiln K-h).
  Under the relocation such a namespace has two views, and from a moving view
  two routes to it can come to name different ones (a namespace and its
  alias, two directive paths, two aliases). From `S` or `Out` they cannot
  (lemma L1: an alive route from there never reaches `M`), so an exposed step
  is `unseen` only when the walk reaches it with `cur = M`. A qualified lookup
  with no written directive step is whole: Kiln's `Qualified` set records one
  route per retained declaration and does not coalesce a namespace with its
  alias or two aliases of one namespace (Kiln K-i, confirmed on 253r2's
  `ag_pre.cpp`; Kiln WP-4163 pins it). The root namespace and a namespace
  outside the root, found as themselves, have one view and are never exposed.
- **`denotes(d)`** (design 253r2 §3, 253r3 §3) for every namespace alias and
  every written using-directive `d`, wherever its target lies: the view the walk of
  `d`'s own target name `T`, as written, ends in. `T` is the name whose rows `d`
  holds (`enclosing == d`, Kiln §18.3; role `ns-alias` or `using-directive`).

  ```
  no rows, a cycle, or T's terminal row found something that is not a namespace or alias   → unseen (alias_dead)
  w := W(T, S), started at Out if T follows `::`, else at π(d)
  w is Alive{cur}                                             → cur      (Out, S or M)
  w is Dead                                                   → unseen (alias_dead)
  w is Unseen(c)                                              → unseen (c)
  ```

  An unseen target passes its own cause (coordinator ruling, WP-253 fix
  round 2: an exposed step in the target walk is `step_multi`, an incomplete
  route set `route_incomplete`); `alias_dead` is only for a dead target, a
  cycle or a target with no rows.

  There is no "passes through the root" arm: a target through the root's
  name gives `S` because the root's name sets `cur := S` and the rest of the
  walk stays alive. There is no "outside the root" arm either (253r3 §3): a
  target that reaches a namespace outside the root through a root alias on
  the other side, through a using-directive in the root on the other side, or
  through an alias in an inline namespace of the root on the other side is
  dead as written, and its spelling finds another namespace in the image
  (`rq_udir_target_outside_root_dead_as_written_not_keep`,
  `rq_alias_target_outside_root_dead_as_written_not_keep`,
  `rq_udir_target_outside_root_staying_holder_moving_alias`). A target that
  names the outside namespace itself, or reaches it through an alias on the
  walk's own side or outside the root, denotes `Out`. A dead target is `unseen` in every position (an alias of
  a moving alias, `M2 = legacy::L`; a rooted alias through one,
  `L2 = ::legacy::L`; a relative target whose hop is on the other side; an
  alias at `Out` or `S` naming an alias at `M`). `denotes` is always computed
  with `root_side = S`, also inside `W(name, M)`: the alias's bytes do not
  change because a name using it is rerooted. Exposure applies inside target
  walks (`namespace L = a;` in a moving opening was an exposed step from `M`
  before K-g; with WP-4163 `a` has a route set and is walked). Until WP-245 makes the fold's U1/U3 decisions
  readable it is *as written* (A-as-written: the fold does not retarget a
  directive or alias whose target P0 read as alive). Memoised.
- **`carried(s)`** (design 253r3 §4) for a using-shadow `s` found on a route.
  `u` is the using-declaration that introduced `s` (Kiln `shadow_using`); `U`
  the name whose rows `u` holds with terminal role `using-decl`.

  ```
  no such name, or more than one                          → false
  o := P0's outcome for U (§11.3; memoised; in progress or no holder → false)
  o is keep                                               → true
  o is reroot or spell_<s> V, and U has a claim site      → true
  otherwise                                               → false
  ```

  An edit counts because it keeps the declarator's entity and leaves the
  shadow's place and π as they were; it assumes the edit is written
  (A-applied: K2 refuses the names through a shadow whose declarator's claim
  it declines). A `using enum` declaration introduces its enumerators'
  shadows and holds one such name, the enumeration's, so they are carried by
  the same rule (WP-580, `spec/landed/migrate/WP-580.md`). Block-scope and
  class-scope shadows are class L and are not asked.
- **Leader.** The first component of a written name: the row reached from a
  row by following `qualifier` entry links; a `::` link (global) or a
  decltype/specifier link ends the walk.
- **Lexical unit, holder.** The declaration that holds a row is its
  `enclosing`. A declaration's lexical placement is its lexical context chain
  (Kiln `lexical_ctx`), not its semantic one: an out-of-line member definition
  is in the opening it is written in, a hidden friend in its carrier class.
- **Root opening.** A `Namespace` declaration whose path (unnamed components
  included) is `--from`.
- **Side.** `M` (under the root, in an opening the plan renames: it moves to
  `--to`), `S` (under the root otherwise: it stays), `Out` (not under the
  root). **π** is the side the plan gives a declaration (§11.2); **σ** the side
  the stay set gives a unit (`StaySetPart`, §5.2).
- **Found declarations** of a row: the `found` declarations of its lookup
  routes (Kiln §18.16) when Kiln records them complete; for a dependent row
  without routes, the `found` members of its definition's found set (§18.12);
  otherwise the declaration the row records (`found`, else `entity`). A
  using-shadow counts as itself. Routes Kiln marks incomplete give none.
- **Namespace view.** The namespace that holds a declaration semantically (its
  first `Namespace` context), seen from one side: the `M` view of a namespace
  under the root is spelled under `--to`, the `S` view under `--from`.

### 11.2 The world π and placement honesty H

π is defined for every declaration of the unit:

1. A root opening's side is `M` if the plan holds a `replace` claim at its name
   token (`plan_blocks`, §9), and a declaration under it is `M` unless it lies
   in a run the plan wraps (§9.2); otherwise `S`. The plan records, for each
   root it renames with wraps, the root's **segments** (`RootSegments`): the
   tiling of its body `[body_lo, body_hi)` by the wrapped runs, each segment
   `S` (a run) or `M` (between runs); a declaration whose extent lies in an
   `S` segment is `S` (WP-300). A using-shadow has no extent of its own: it is
   read at its using-declaration (Kiln's `Ast::shadow_using`), whose span its
   unit shares (§4.4). The census fails closed (an error, not a
   refusal) when the plan records segments for a root it does not rename,
   when segments do not tile the body, and when an insertion claim lies in no
   renamed root's segments: π cannot place that wrap. (Before WP-300 no wrap
   claim was emitted and a plan holding an insertion claim failed closed.) So
   does a plan holding a `replace` that is not at the
   tier-0 name token of a root opening of the unit: every `replace` must rename
   a root opening π reads as `M`. A rename in a macro body (tier 2, 193-G2), at
   a macro argument (tier 1) or at a macro invocation fails closed; on `main`
   such an opening is refused (`macro_body`, `crossing`, §9) before any is
   written.)
2. Any other `Namespace` declaration takes the side of the first root opening
   on its lexical context chain, and is `Out` if there is none.
3. Any other declaration takes the side of the first `Namespace` declaration on
   its lexical context chain, passing through linkage specifications, `export`
   blocks, classes, functions and enumerations; it is `Out` if the chain reaches
   the translation unit first (a qualified definition written outside every
   opening, `int legacy::f() {}` at file scope, is `Out`; as a found
   declaration its side is θ, below).

π is read from the plan's claims, never from the stay set (RQ-1).

**The found side θ** (RQ-25; design 253r3 §5). π is lexical; lookup finds a
name in the views of its namespace where the entity is introduced. For a found
declaration `d` that is not a namespace, an alias or a using-shadow:

```
in_context(d):  L := the first lexical context of d that is not transparent (Kiln `is_transparent`);
                L is a namespace opening or the translation unit, and
                enclosing_namespace(L) == enclosing_namespace(d)
in_context(d)                      → π(d)
else p := Ast::prev(d):   some     → θ(p)
                          none     → π(d)
more than 1024 links               → none (unseen, placement)
```

A declaration written in an opening of its own namespace has its π. One
written elsewhere that redeclares (a qualified definition at file scope or in
an enclosing opening, a friend that redeclares, a block-scope redeclaration)
introduces nothing and takes the side of what it redeclares. One written
elsewhere with no earlier declaration (a friend's or a block's first
declaration, a tag first named in a class) declares its entity into the
namespace enclosing its text: π. `need`, the direct spelling's side and the
contest's found sides read θ; H, `found_refused`, the pins and every holder,
alias, directive and shadow read π (`rq_found_side_chain_rule`,
`rq_found_side_definition_at_file_scope`,
`rq_found_side_friend_redeclaration_other_side`,
`rq_found_side_block_scope_redeclaration`).

**H (placement honesty)** holds for a unit when, for every root opening in an
owned file at which the plan holds a `replace` or a `keep`, every member of the
opening (recursively through nested openings, linkage specifications and
`export` blocks; the units of §9 M1), whose unit key exists, has σ(unit) =
π(member). Implicit and invalid members are not checked (Kiln
`DeclFlags::IMPLICIT`, `INVALID`): a namespace-scope anonymous union's
variable and `IndirectField`s are written by the union's text and share its
unit, so they would only repeat its break (`rq_world_h_skips_implicit_members`).
Under a root that the plan wraps, a variable-template instance that Kiln
records as `SpecKind::ImplicitInstantiation` takes its segment from the
written pattern recorded by `SpecInfo::from`. σ is read through
`BasisLookup::is_stay`, which records the
consulted entry. A unit with σ ≠ π fails the map as a broken basis (RQ-1),
with the error `h_violation: broken basis (RQ-1): <unit> (π <side>, σ
<side>), …`. On `main`, where the fold does not yet refuse a mixed block
(195r §2) and no wrap is emitted, every stayer of a renamed mixed block breaks
H: the census counts it (`m4.rq.h_violation`) and the checked entry point
fails. A root opening the plan refuses (a `refuse` claim at its anchor) holds
neither claim: π reads it `S` and H is not checked there, so on a round with
refusals `h_violation` is 0 exactly where the refused opening's units would
break it. A refused nested opening inside a renamed root changes no π: its
members keep the root's `M` (WP-253 ruling 3). The census labels such rounds
(`m4.rq.round.*`) and counts a contest whose found declaration lies under any
refused opening, root or nested, as `contested_refused` (§11.3, WP-253 item 6).

**Entry points.** `requalify::survey_unit` (the census) runs `plan_blocks` and
then §11.2–§11.3, and counts H without enforcing it. A basis refusal
`plan_blocks` does not plan (`unplanned_refusal`, §9 SF-B2; WP-194 consumes them)
does not fail the census: its block (or nested opening) is left without a claim,
so π reads it `S` (it is not applied this round), and it is counted
(`m4.rq.unplanned_waived`). `requalify::census_unit` waives nothing and fails on
an unplanned refusal as `plan_unit` does, and on a break of H (RQ-1).

### 11.3 Row classes and P0

Every row is in exactly one class, the first of this table it matches (RQ-2).
The role match is closed: no default arm; a row that fits no class stops the
work with `unclassified row (RQ-2): role <role> at <file>+<offset>`.

| Class | Matches | Kiln facts read |
|---|---|---|
| L local | the row's `found` (else `entity`) is a template parameter, a function parameter or a label, or its semantic context (a structured binding's included: one at namespace scope is a member of the namespace and not local, `rq_row_class_l_transparent_contexts`), past linkage specifications, `export` blocks and unscoped enumerations, is neither a namespace nor the translation unit (a block, class or scoped enumeration scope); a row with no `found` or `entity` of its own (a dependent row) whose found declarations (§11.1, the sources P0 reads) include one that is local by the same test (a dependent `legacy::C::sm(t)` whose definition set is `C::sm(int)`, `C::sm(long)`: lookup stops in the one scope it finds the name in, so the set is that scope's; `rq_row_class_l_dependent_class_member_set`); a row that found nothing and whose role is `member`, `designator` or `label` | `found`/`entity`, else the found declarations; the declaration's kind and context (Kiln `is_transparent`) |
| X read-only / uneditable | the whole written name has no tier-0 file range in an owned file: either end is a macro location, Kiln marks the range inexact (`REF_INEXACT`), the range is refused, it is a macro argument's, or its file is not owned | file class; the tier of the tokens (R8, R12) |
| O operators, literal suffixes | role `operator` or `ud-suffix` (token-less selections are class O too, and are not rows) | `RefRole` |
| A ADL | `how == Adl`; a dependent row whose definition's found set allows ADL; a row with a `SpecRef` whose `how == Adl` | `how`, found set flags, specialisation rows |
| T declaring tags | role `elaborated` that is not a friend declarator (`struct S;` naming an existing `S`, an opaque enumeration redeclaration). Kiln's `ElaboratedOutcome` (`Found(E)` where every declaration of `E` is a moved elaborated use) is not readable yet: such a row is role `type` and is classed N (WP-248 handback) | `RefRole`, `enclosing` |
| D declarative | roles `using-directive`, `ns-alias`, `using-decl`, `redecl` (a declarator-id, qualified or not), `base`, `spec-target`; role `elaborated` held by the class granting friendship (Kiln §18.3) or by a friend declaration | `RefRole`, `enclosing` |
| N named references | roles `expr`, `member`, `type`, `template`, `nns`, `mem-init`, `concept` | `RefRole` |

A `designator` or `label` row that is not class L fits no class.

An unqualified declarator-id is class D like a qualified one (WP-249 fix
round 4). Kiln WP-4215 records unqualified redeclarations as `redecl` rows
(`void [f]() {}` after `void f();`). P0 reads such a row like any other
(RQ-3). When its found declaration moves with it, P0 keeps it, and so the
claim is `keep` (`rq_unqualified_redecl_with_its_declaration_kept`). A
proposed spelling that adds leading `::` to a function or variable, moving
or retained, requires the exact-site certificate in §11.5 (WP-252). Clang 19 and verify reject the image of
a moved `inline int cf(int)` that redeclares a dependency's retained
`extern "C"` `legacy::cf`. The image is `inline int ::legacy::cf(int)`
inside `namespace acme` (`rq_c1b_clinkage_unqualified_redecl_rejected`).

Each row is classed by the table on its own; a written name then takes one
class (RQ-14), in this order: L when its anchor is L (nothing of it is
written); X when a component from the leader through the anchor is X, or the
terminal's whole written name is not editable (a macro in the middle of a
qualifier, `legacy::NS::f()` with `#define NS a`, makes the name X:
`rq_row_class_x_macro_mid_qualifier`); D when the terminal's role is
declarative (a D role of the table, or a friend declarator), whatever the
anchor's role (`legacy::C::f` in a qualified declarator-id is D although its
anchor `C` is a type); else the anchor's class. The anchor row carries the
name's class and P0; prefix and tail rows keep their own class and propose
nothing (`prefix`, `tail`). Only an anchor whose name is class D or N has a
claim site: its own whole written name's tier-0 range. A tail is found in the
anchor's scope, so its spelling follows the anchor's and it is not asked
again (design 195-Ka §3.1 does not name this outcome; it is `tail` here).

Class A's third source adds nothing to its second on a parsed unit: Kiln
§18.12.4 states, for a specialisation's row `r` of an entry with found set `S`,
"`r.how == Adl` implies `S` has `ADL`" (the whole sentence: "For a row `r` of
an entry with set `S`, in a specialization without errors: `r.how == Adl`
implies `S` has `ADL` and `r` is not from `S`"; a unit with errors fails its
parse, `ObserverErrors`, before any survey); a `SpecRef` is recorded only for
a `DEPENDENT` entry or a member qualifier's component (§18.9.1), whose lookup
is not argument-dependent; and every dependent call whose lookup may be
argument-dependent has a set, flagged `ADL` (§18.12.2: an unqualified
dependent call, "`ADL`: argument-dependent lookup at each instantiation adds to
it"; the same with nothing visible, "empty: lookup ran and found nothing" and
"`ADL`: only argument-dependent lookup can resolve it"; a dependent operator,
"`ADL`"), so the second source already holds for any entry the third could. It
is kept as the record Kiln gives and pinned on hand-built rows (`rq_class_a_sources`). Keyed substitution rows (`SubstRef`,
§18.14) are not a source: they are recorded only under
`ParseOptions::written_ref_keys` ("opt-in under the table"), which Slip never
sets, and `slip_kiln` refuses `-fkiln-written-ref-keys` in a compilation
command.

**P0** (RQ-15; design 253r §2), computed for every written name and counted,
never written by K1. It is read once per name, at the row that carries the
name's outcome: its anchor, or the terminal of a name with no anchor.
For an unqualified bound `mem-init` marked `Injected`, Kiln's `how` record
identifies class lookup (`kiln/spec/ast.md` §18.7.2). P0 reads it as a
member route with no namespace placement requirement.

**The walk** `W(name, root_side) → Alive(used_root) | Dead | Unseen(cause)`,
with `root_side ∈ {S, M}`, over the components from the leader through the
anchor (through the terminal for a name with no anchor). State: the view
`cur ∈ {Out, S, M}` (design 253r2 §2.2).

```
cur := Out if the leader follows `::`, else π(holder)
static check: any component with an Unseen event (its cause)               → Unseen
for each component c, leader through anchor:
    R := c's routes to read:  a step: every route;
                              an anchor: the selected routes, or every route when none is selected;
                                         a using-declarator (role using-decl): every route
    each route in R is run from the same cur and gives Alive(view), Dead or Unseen(cause):
        c is exposed and cur == M                                          → Unseen (its cause)
        for each step:
            Inline(n), the implicit directive of an unnamed namespace     → nothing
            Udir(d):  need(π(d))
                      t := denotes(d)                                      (unseen → Unseen)
                      if c's lookup is unqualified, π(d) == M and t == S   → Dead   (Shift, RQ-22)
                      cur := t
        f := the route's found declaration
        f is the root namespace:             cur := root_side;  used_root := true
        f is a namespace outside the root:   cur := Out
        f is any other namespace:            nothing
        f is a namespace alias:              need(π(f));  cur := denotes(f)            (unseen → Unseen)
        f is a using-shadow:                 need(π(f));  not carried(f) → Unseen (shadow_dead)
        otherwise (c is the anchor):         need(θ(f))                                (no θ → Unseen (placement))
        the route is argument-dependent (Kiln `AdlNamespace { ns }`) and Kiln records bringers of ns (WP-398):
            for each bringer b of ns, c(b) its namespace-scope carrier:
                                              cur := θ(c(b));  need(θ(f))               (no θ(c(b)) → Unseen (placement))
            a need that fails there, on a selected route, is Dead at a bringer (WP-264)
    the component, by the first rule that matches (RQ-26):
        some route is Unseen                                   → Unseen (the first such route's cause, in Kiln's route order)
        c is a step and two alive routes left different views  → Unseen (step_disagree)
        c is the anchor, some route is Alive and every Dead
          route is Dead at a bringer                           → cur unchanged (WP-264)
        some route is Dead                                     → Dead
        c is a step                                            → cur := the alive routes' one view
need(p):  alive iff p == Out or p == cur;  else Dead
```

- A namespace is never asked for a side (RQ-14). Its view is `cur`, carried
  from the root's name, the holder, or an alias's `denotes`.
- `need` is the only test. It reads π of a declaration on the route. It never
  asks what else the view holds.
- **An argument-dependent route is read from its bringers** (WP-398,
  `spec/landed/migrate/WP-398.md`). Its lookup is made in `ns` as the
  associated entities that bring `ns` place it ([basic.lookup.argdep]/2), not
  from the call's holder: the route enters the view θ(c(b)) for each bringer
  `b` Kiln records for `ns` (`kiln/spec/ast.md` §18.7.4) and needs θ(f) there.
  c(b) is `b`'s namespace-scope carrier, its unit as the members fact reads
  it (`namespace_scope_unit`, one reader): `b` for a namespace member, else the
  class or function at namespace scope on its chain of semantic parents (a
  nested class's outermost class; a local class's or a lambda's closure type's
  enclosing function or class; an instantiation's template, W4), since a
  class's associated namespace is the innermost namespace enclosing it.
  A route holds when every bringer does (a conjunction, stricter than the
  lookup hold's `adl_ns`, §4).
- **A route dead at a bringer does not kill an anchor another route holds**
  (WP-264). On the anchor's selected routes, a `need` that fails after a
  bringer's view is a death at a bringer; when every dead route of the
  anchor died so and some route is alive, the anchor holds (RQ-26's table
  above). It is sound because the routes read are the selected declaration's
  (Kiln §5 K-a): (1) the alive route proves the selected declaration is
  still found in the image, through the same declarations Kiln recorded
  (T1, design note 253r2 §2.1); (2) the dead route only takes candidates
  away: overload resolution's best viable function is better than every
  other viable candidate ([over.match.best]), so removing candidates other
  than it cannot change it, and the selected one is not removed, by (1);
  (3) a candidate the image adds (the moved bringer's namespace in `--to`,
  a resident or an arrival) is not P0's: it is the judge's, as for every
  kept name, and `slip verify` compares the callee of every call, so a
  kept call that selects another function is rejected, never accepted
  (`wp398_kept_adl_call_resolving_elsewhere_is_seen`). A `--to` resident the
  moved bringer brings in is that case, so the rule is optimistic and
  verify settles it. Such a keep is recorded with the unit that holds it.
  When verify rejects the observer with a finding on that unit, the
  publication gate makes the unit a **bringer holder** (basis root
  extension 34) instead of freezing the observer. In a bringer holder the
  next round walks every name as WP-398 did: a route dead at a bringer
  kills the anchor. So, in order: (a) the call is spelled as before WP-264
  and the bringer moves (`wp264_resident_candidate_spelled_after_verify`);
  (b) only if that spelling is refused (a pasted call, `crossing`) does
  the refusal pin the bringer (WP-398's pin), and the bringer stays
  (`wp264_resident_pasted_call_pins_its_bringer`). The set only grows, and
  the input is verify's finding plus Kiln's recorded routes: Slip decides
  no lookup.
  A mover the bringer's new namespace holds was a candidate before too, and
  lost. A route that died
  otherwise (a `need` from the holder, a directive, a `Shift`) still kills
  the anchor, as does a dead route at a step, and so does a dead
  argument-dependent route of a row that selected nothing (a dependent
  row): its routes are every candidate's, and (1) does not hold for the
  one instantiation selects. A call whose selected declaration only the dead
  route reaches is spelled (`rq_walk_adl_route_from_bringer`; through the pipeline S4 keeps that bringer, `wp264_better_candidate_only_through_bringer_keeps_bringer`).
  LLVM's `INITIALIZE_PASS_DEPENDENCY(DominatorTreeWrapperPass)` in
  `SafepointIRVerifier.cpp` is the shape: the pasted call is found through
  `using namespace llvm;` and through `PassRegistry`; before, `PassRegistry`
  moving killed the anchor, the pasted name refused `crossing`, and its pin
  kept `PassRegistry` and every pass initializer with it
  (`wp264_pass_dependency_kept_while_registry_moves`).
- A refusal of the name pins the carriers' units: on the routes
  read (§11.9 (1), `shadow_dead`, `step_disagree`, `inline_view`), and with
  the holder and found units for a name that cannot be edited where it is
  written (`crossing`, `pasted`), since staying a moving bringer keeps its
  route. With no bringer recorded the route is read as before: the
  found declaration alone, from `cur`.
- **Placement and view agree.** A found declaration whose θ (§11.2) is `Out`
  while the namespace holding it is under the root, or `S`/`M` while it is
  not, and an alias, directive or shadow whose π parts from its holding
  namespace the same way, makes its component `Unseen` (`placement`): π is lexical
  and the view semantic, and where they part P0 cannot say which view holds
  it (`rq_placement_view_mismatch_is_unseen`; the parsed case is the
  enumerators of an enumeration defined at file scope,
  `rq_placement_enumerator_of_file_scope_enum_is_unseen`). For a block
  using-directive, its placement and the starting view of its target use
  the holder side of the directive's function recorded by
  `Ast::using_directive_scopes`. A definition outside its namespace can
  have a different lexical side from that function's holder side (WP-306).
- A step's alive routes must leave one view, else the name is `unseen`
  (`step_disagree`, RQ-26: the direct spelling would repeat the ambiguity
  when the second declaration is in the same inline namespace set,
  `rq_step_disagreement_inline_alias_twin_is_unseen`); an anchor's are not compared (its found
  declaration is one entity wherever it moves, RQ-21). A step reads every
  route, never only the selected one: for two aliases of one namespace
  "selected" would hide the second. Rule 1 precedes rule 2: a step with an
  unseen route is unseen by that route's cause even when its alive routes
  disagree (`rq_walk_route_agreement_two_aliases`: `Q::L` from a moving `h`
  stays `step_paths`, its exposed route's cause, not `step_disagree` as design
  253r3 §9 expected).
- **A using-declarator reads every route** (coordinator ruling on WP-253 fix
  round 3, 2026-12-03). It introduces every declaration its lookup found
  ([namespace.udecl]/1), so all of them are its anchor's found declarations:
  two sides give `split`, and `carried` (§11.1) is false for its shadows. The
  test is the row's recorded role; Kiln marks one route selected on such a row
  today (ledger row 107, Kiln WP-4236), and when it marks every route or none
  the plain anchor rule covers it
  (`rq_shadow_split_declarator_overload_bound_by_call_not_keep`,
  `rq_shadow_split_declarator_sides_swapped`,
  `rq_shadow_split_declarator_template_set`). A declarator whose found
  declarations are on one side (`using std::swap;`) is unaffected.
- W is a pure function of hand-buildable events (`need`, `udir`, `enter`,
  `root`, `unseen(cause)`, `exposed(cause)`, `shift`), unit-tested without a
  parse (`rq_walk_keep_reroot_spell`, `rq_walk_need_out_always_alive`,
  `rq_walk_step_combination_is_total`, `rq_walk_exposed_only_from_m`,
  `rq_walk_shift_is_dead`, `rq_walk_namespace_outside_root_sets_out`,
  `rq_denotes_dead_or_unseen_target_is_unseen`).
- A row with no holder has no start, and when the walk needs it the census
  fails closed (`requalify: row … has no holder`), never reading a side: Kiln
  §18.2 gives `enclosing` "`None` only when the table was filled without a
  TU", so no parsed row reaches that arm (`rq_holder_side_none_fails_closed`
  pins it on hand-built rows). A leader after `decltype(…)::` starts at the
  holder (`rq_side_text_leader_rules`).

**Reading a component's routes** (design 253r2 §2.3; on the Kiln pin with
WP-4004 and WP-4142):

```
routes_of(c):
  route_state(c) == Incomplete, or route_flags(c) & ROUTES_AMBIGUOUS       → Unseen(route_incomplete)
  route_state(c) == Complete:
      each Ordinary or Qualified Route → (found, qual_steps(route), route_selected)
      a complete set of Member routes → keep its class lookup with no namespace placement need
      a complete empty set → read as NotInScope, below, over the declarations the row records
  route_state(c) == NotInScope:
      c's lookup is in a namespace or global, and c found something        → Unseen(route_missing)
      c's leader link is a specifier (decltype, splice) and c is not local → Unseen(specifier)
      c's lookup is unqualified:                                           the first-path record
          for each found declaration f (the row's, or each candidate of a dependent row's definition set):
              status := udir_path_status(c)   (pattern_udir_path_status(c, f) for a candidate)
              FailClosed                                                   → Unseen(path_fail_closed)
              Absent:      G1: using_directive(c) names a written directive → Unseen(record_disagree)
                           route (f, no steps)
              Complete(p): G2: using_directive(c) names a written directive not in p → Unseen(record_disagree)
                           route (f, Udir(d) for d in p)
```

`route_missing` has two sources. For a component after `.` or `->` on a
type-dependent object Kiln records no route on purpose (WP-5523): the class of
the object is searched too, at instantiation (`spec/landed/migrate/WP-567.md`,
"Known limits"). For any other component it is a Kiln defect.

G1 and G2 compare two Kiln records that must agree; a disagreement is
`unseen` and a Kiln defect to report, never a choice between them
(`rq_route_record_disagreement_is_unseen`, `rq_route_path_fail_closed_is_unseen`,
`rq_route_ambiguous_set_is_unseen`, `rq_route_missing_on_qualified_component_is_unseen`).
A step read from the first-path record, or from a `Qualified` set with a
written `Udir` step, is exposed when it denotes a non-root namespace under
the root (§11.1); one read from an `Ordinary` set is not (that set lists every
distinct route, Kiln §18.16.4 C2).

Which routes are read: an anchor reads the routes Kiln marks
`route_selected` (the declaration overload resolution or the lookup chose),
or every route when it selected none (a dependent row, a found set); a step
reads every route, and its alive routes must leave one view (`rq_route_selected_only`,
`rq_walk_every_selected_route_is_read`, `rq_walk_step_combination_is_total`). A
complete set with no route (a lookup no route set describes, such as a class
member or a built-in winner) is read as `NotInScope` over the declarations
the row records, so the found set is the same whichever record gave it. Since
Kiln K-g (WP-4163) an unqualified namespace or alias name has a route set, so
exposure (a) is left to rows Kiln still gives only a first-path record; a
qualified step reached through a written directive stays exposed (b)
(`rq_step_qualified_two_paths_not_reroot`). Namespace-qualified operator
declarator-ids use their recorded redeclaration routes (Kiln WP-4535). A
`Member` route (Kiln WP-4537) keeps the selected member of the type-valued
qualifier. For a dependent pattern at a specifier anchor, Kiln's
`DependentLookupKind::TypeMember` (WP-4626) also establishes class lookup
before it has an entity. The operand's written names retain their own
outcomes. A generic specifier link without the lookup kind still refuses as
`specifier` when its anchor is unresolved and no other record establishes
class lookup.

**The outcome**, the first row that matches:

| # | Premise | Outcome |
|---|---|---|
| 0 | a specifier anchor whose Kiln pattern records `TypeMember`, with no incomplete or ambiguous route set | class L, `keep` |
| 1 | a static `Unseen`; or `W(name, S)` is `Unseen`; or `W(name, S)` is dead, the name passes the root's own name, and `W(name, M)` is `Unseen` | `unseen` (RQ-16), with the cause of the first `Unseen` reached |
| 2 | the anchor found nothing, or found a namespace among other declarations (a namespace has no side, whatever else is found and in any order: `rq_p0_namespace_has_no_side`) | `none` |
| 3 | `W(name, S)` is alive | `keep` |
| 4 | `W(name, M)` is alive and used the root | `reroot`: the root's own components replaced by `--to`; nothing else of the name changes (RQ-17) |
| 5 | the anchor's found declarations have one side `s` and one view `V` (`V` not under the root when `s` is `Out`) | `spell_<s> V`: the name up to the anchor replaced by the full path of `V` on side `s` |
| 6 | the found declarations are on two sides | `split` |
| 7 | else | `view_split` or `none`, by the view rule below |

A name with no anchor reaches rows 1–4 only when its walk has a `need` (an
alias on the way); otherwise it stays `prefix` and the fold decides it, and
in row 5 it is `none`. A name that is not rooted (its start is π(holder))
never reaches row 4: `keep` or the direct spelling. `spell_out` is reachable
(the direct name of a declaration outside the root). `split`, `view_split`
and `none` propose nothing; K2 (WP-249) refuses or holds them, and refuses
`unseen` (`route_unseen`). `unseen` is not replaced by the direct spelling
even where that spelling would be right: it would write edits that Kiln K-g
then turns back into `keep`.

A direct spelling is a name nobody wrote: P0 has no lookup record for its
components. When the image holds a moving alias that denotes `S` beside the
`M` view of the namespace it is named after, the spelling is ambiguous there;
a qualified namespace name that finds two namespaces is an error, never
another binding, so the judge rejects the image
(`rq_direct_spelling_meets_cross_side_alias_judged`). The fold's alias
retarget (WP-245) removes it.

**Causes of `unseen`** (design 253r2 §2.6), counted over class D and N names
as `m4.rq.unseen.<cause>`: `route_incomplete` (a set Kiln marks incomplete or
ambiguous), `route_missing` (a qualified or global component that found
something with no route set, see above), `path_fail_closed` (Kiln's
first-path record failed closed), `record_disagree` (guard G1 or G2),
`specifier` (after `decltype(…)::` or a splice, the anchor not local),
`placement` (θ or π and the view part), `alias_dead` (a `denotes` target dead as
written), `shadow_dead` (a using-shadow whose declarator's outcome does not
keep its entity), `step_multi` (exposure (a)), `step_paths` (exposure (b))
and `step_disagree` (a step's alive routes leave different views). The census
stop's 0.5 % bar is read per cause; with K-g on the pin (WP-4163)
`step_multi` is left to rows with only a first-path record, and a count over
the bar is a Kiln request, reported, not tuned. Any other cause over
the bar, or `contested_unseen` not 0 from another cause, stops the unit.

- `view(r)`: the namespace holding a found declaration semantically is Kiln's
  `Ast::enclosing_namespace` (the innermost enclosing namespace's first
  declaration, so every opening of one namespace is one view). The view of a
  row is defined only when one namespace holds every found declaration, and
  is read after every found declaration's view: Kiln does not specify the
  order of a found set ("clients treat them as a set", §18.12.3), so no rule
  may read a "first" one (`rq_spell_view_order_independent`). Over every
  found declaration's view: `none` when any found declaration is held by no
  namespace (the global namespace has no view to spell toward), whatever the
  other views are and whatever their order; else `spell` when one namespace
  holds them all (`rq_spell_view_namespace_row`), and `view_split` when two
  differ (a closed set spanning `legacy::a` and `legacy::b`, where a spell
  toward either would drop the other's candidates;
  `rq_spell_view_split_across_namespaces`). Kiln's contracts do not make the
  `none` arm unreachable: π is lexical and the view semantic, so a declaration
  written inside a root opening but held by the global namespace (a friend
  redeclaration `friend int ::gf();`) has a side `M` or `S` and no view.
  Review-248 d found no parsed row that reaches it (each such shape also finds
  an `Out` declaration and is `split` first); the arm is pinned on hand-built
  views.
- Aliases (design 253r §2.4, review-253 F6, 253r2 §3): `namespace NA =
  legacy::a;` at file scope denotes `S` as written, so `NA::ka()` (a stayer)
  keeps and `NA::ga()` (a mover) is `spell_m legacy::a`
  (`rq_alias_split_target_respells_mover`); an alias with a relative target in
  a moving opening (`namespace L = a;`) has an exposed target step from `M`,
  so `legacy::L::g()` is `unseen` until Kiln K-g and `reroot` with it
  (`rq_alias_in_moving_opening_reroots`); an alias whose target walk is dead
  as written is `unseen` (`alias_dead`) wherever it is used
  (`rq_alias_of_moving_alias_not_keep`,
  `rq_rooted_alias_through_moving_alias_not_reroot`); a block-scope alias is a
  step, and the name is class N at its anchor
  (`rq_alias_block_scope_tail_mover`); the three positions are pinned by
  `rq_name_anchor_alias`; an alias or directive whose target reaches a
  namespace outside the root is read by the same walk, with no arm for the
  resolved target (253r3 §3).
- A qualified definition at file scope (`void legacy::C::m() { f(); }`) still
  starts at `Out` and so over-proposes `spell`; the judge corrects it (fixing
  the start side belongs with class D declarator names in K2).

P0 keys on the found declaration's placement (RQ-3, RQ-4): an `extern "C"`
function declared in the old root by a read-only dependency and called
unqualified from moved code is `Spell(S)` (`195k-cxx/c1_pre`); when lookup finds
a moving owned declaration of the same C entity, `Keep` (`c1b`); a using-shadow
in a moving opening found through `legacy::x` is `reroot` although its entity
is `Out` (`rq_row_found_side_using_shadow`).

Since WP-234 holds the caller of a read-only dependency's declaration in the
old root, `c1` and `c1b` as written above (no other declaration in `g`'s
opening) plan `g` as staying: `c1` keeps (found `S`, holder `S`) and `c1b`
spells toward the `M` view (found `M`, holder `S`), both in a basis the census
accepts (`rq_row_class_c_linkage_held_caller`). The outcomes above are reached
only when the opening also holds a mover, so that it is renamed whole and `g`
breaks H (a broken basis; `rq_row_class_c_linkage_found_decl_side`). Their
fixtures need that mover to stay reachable after WP-234 until a basis exists in
which `g` moves and the found declaration stays.

**RQ-14** (design 195-Ka §3.1; closes WP-248 F4). P0 is evaluated once per
written name, at its anchor (§11.1; amended by 253r: a namespace alias is a
step, not an anchor). A namespace has openings on both sides
(any kept opening and any renamed one, read-only or owned), so π of a
namespace is undefined (195-K §2.2 and §2.5 define π for declarations) and
no rule reads it: before RQ-14 a row naming a namespace took the side of the
unit's first opening, an answer that depended on include order (349 of the
357 contests on LLVM `lib/Support`). The prefix rows propose nothing and
have no site, so they are never contested; the walk reads them (the root's
name sets the view, an alias's placement is needed). `m4.rq.names_namespace`
counts rows whose recorded declaration (`found`, else `entity`) is a
namespace, aliases excluded (a namespace alias is a `NamespaceAlias`
declaration). Pinned by `rq_name_anchor_include_order` (0 contests in both
orders), `rq_row_names_namespace_owned_kept_and_renamed`,
`rq_row_names_namespace_mixed_and_all_movers` (an opening refused as mixed
and one of all movers, 0 contests in both orders) and
`rq_name_anchor_alias`.

**Contests** (WP-253 item 2; RQ-18, design 253r §3) compare a site's
proposal in an observer-independent text form, the bytes an observer would
write there: `keep`; `reroot`; `spell_<side> <path>`, where `<path>` is the
view's namespace path **with inline and unnamed components removed**;
`split`; `view_split`; `none`; `unseen`. Two observers agree at a site iff
they would write the same bytes there, never by a `DeclId`
(`rq_contest_compares_path_and_side`). The elided path is exact, not lossy:
which inline components appear is decided by what the row wrote, and the
site's text is the same for every observer; `reroot` has no path for the same
reason. Two units that find `v1::f` and `v2::f` and both write `acme::f` are
both right (`rq_contest_inline_namespace_unqualified`,
`rq_contest_inline_namespace_per_unit`,
`rq_contest_key_elides_inline_and_unnamed`); a real disagreement still is one
(`rq_contest_inline_namespace_true_split`: `keep` against `reroot`). A
contested site is in exactly one kind, the first that matches (design 253r2
§4):

1. `contested_refused`: some observer's found declaration lies under an
   opening that observer's plan refuses (a `refuse` claim at the opening's
   anchor), a root or a nested one: any opening on the lexical chain from the
   one that holds the declaration up to its root, through linkage
   specifications, `export` blocks and every other context
   (`found_refused`, WP-253 ruling 3; `rq_contested_refused_through_linkage_block`).
   The flag is set when ANY found declaration of the site is so placed
   (`rq_found_refused_any_of_two`). At a refused root π is `S` and H is not
   checked (§11.2); at a refused nested opening π is unchanged (its root's).
   Either way the contest is the refused round's, not a requalification
   question (`rq_contested_refused_round_redeclaration`: one entity, with a
   redeclaration in a refused mixed root and one in a root of all movers).
   In the shapes probed (WP-253 ruling 3 handback), a refused nested opening
   inside a renamed root makes no contest of its own: a redeclaration in a
   renamed root is `M` as its own is, and one in a kept root is a stayer,
   whose declaration in the nested opening is uncovered and refuses the root
   (rule H-F). The flag is observable on the
   site (`rq_found_refused_nested_opening`,
   `rq_refused_nested_stayer_refuses_root`).
2. `contested_h`: some observer's found declaration breaks H.
3. `contested_unseen`: some observer's outcome is `unseen` (its route is not
   seen, so its outcome is no answer to compare).
4. `contested_side`: one entity (by its key) is found on two sides (θ,
   §11.2: a header declaration in one observer and a file-scope definition of
   it in another are one side, `rq_contest_file_scope_definition_is_one_side`), over
   every observer (the C-linkage shape of 195-K §4.4;
   `rq_contest_c_linkage_is_contested_side`).
5. `contested_split`: over every observer, the sides the walks demanded (π
   of each `need`) are not one side: observers see different overload sets,
   or reach the name through hops on different sides. For this
   classification only, `Out` counts as a demanded side, so a contest whose
   observers need `Out` in one unit and `M` in another is `contested_split`
   (the old meaning; `rq_contest_out_vs_m_is_split`).
6. `contested_view`: that union has at most one side. Then (lemma V) two
   `spell` keys have the same side and differ in the namespace path, and
   `split` or `keep` against `reroot` cannot occur (each demands two sides);
   what remains is observers that agree on the side and reach the name by
   different routes or views (`spell_m legacy::a` against `spell_m legacy::b`:
   `rq_contest_same_side_different_view_has_a_kind`). It is a true contest,
   handled downstream as `contested_split` is.

Kinds 5 and 6 are complements and the first match is unique, so on every
round, refused or not, `contested = contested_refused + contested_h +
contested_unseen + contested_side + contested_split + contested_view`, an
identity of the tally (`rq_tally_kinds_are_total`, over every combination of
marks, demanded sides and one entity on two sides). On a **refusal-free
round** (`m4.rq.round.refused_tus` = 0 **and** `m4.rq.round.unplanned_waived`
= 0) with no H break, kinds 1 and 2 are 0, so every contest is `unseen`,
`side`, `split` or `view`; `contested_side` and `contested_view` are expected
small on LLVM. A waived unplanned refusal leaves its block unclaimed (π `S`,
H unchecked) as a refused root is, while `refused_tus` stays 0, so its
contests can land in `contested_side`
(`rq_waived_root_contest_not_refusal_free`). A census output names its round:
`m4.rq.round.refused_tus`, `m4.rq.round.refused_roots`,
`m4.rq.round.refused_nested` (a refused root is a root opening; a refused
nested opening is counted apart) and `m4.rq.round.unplanned_waived`.

**Macro-body sites** (195-Ka §4): an anchor row of a class X name whose
components, from the leader through the anchor, are each written in a
macro's replacement list (`Sites::name_token`'s `macro_body`), whose bytes
there are in an owned file and whose P0 is `Spell` or `Reroot`, is a body
site (a read-only macro is none: `rq_x_body_site_readonly_macro_is_none`), counted
once over every observer by its bytes (`m4.rq.x.body_sites`). Its pins are
the units a refusal would hold: the movers among the units of its found
declarations, and its holder's unit when the name is not rooted by its
spelling (`m4.rq.x.body_pins`, distinct units; `rq_x_body_site_counters`).
A macro argument, or a name with a component outside the body, is not one.
Since WP-373 a name wholly in one owned replacement list is tier-2 text, not
X (`spec/landed/migrate/WP-373.md` §1): these counters see only the owned
body names Kiln gives no body range.

RQ-4 holds except for dependent rows: their found declarations come from the
definition's found set, whose `found` is the entity's first declaration when no
using-shadow is involved (pending a Kiln request to record the visible
redeclaration there, as routes do).

**Counters** (`m4.rq.*`, registered here per `spec/model.md` §8; K1 reports them
from the census entry points, a shard does not carry them yet):

| Counter | Definition |
|---|---|
| `m4.rq.rows` | Rows of the unit |
| `m4.rq.names` | Written names of the unit (qualifier chains, RQ-14): one per terminal row |
| `m4.rq.rows.<class>` | Rows of class `l`, `x`, `o`, `a`, `t`, `d`, `n` (all seven always present) |
| `m4.rq.p0.<class>.<outcome>` | Rows of a class by P0 outcome `keep`, `reroot`, `unseen`, `spell_m`, `spell_s`, `spell_out`, `split`, `view_split`, `none`, `prefix` (a component before its name's anchor), `tail` (after it) (present when non-zero) |
| `m4.rq.view_split` | Rows whose P0 outcome is `ViewSplit` (no one namespace holds their found declarations) |
| `m4.rq.token_less` | Kiln's token-less selections |
| `m4.rq.h_violation` | Members breaking H (§11.2) |
| `m4.rq.sites` | Anchors of class D and N names with a claim site (tier 0, owned; RQ-14) |
| `m4.rq.names_namespace` | Rows whose recorded declaration (`found`, else `entity`) is a namespace; a namespace alias is not one |
| `m4.rq.hold_gap_udir` | Unqualified names whose walk `W(name, S)` died at a written directive's `need` or at a `Shift` (253r §4, 253r2 §2.6): the outcome is the direct spelling, not `unseen`, and a hold the fold should have made; expected 0 once WP-245 holds whole paths |
| `m4.rq.unseen.<cause>` | Class D and N names whose outcome is `unseen`, by cause (`route_incomplete`, `route_missing`, `path_fail_closed`, `record_disagree`, `specifier`, `placement`, `alias_dead`, `shadow_dead`, `step_multi`, `step_paths`, `step_disagree`; all always present) |
| `m4.rq.round.refused_tus` | 1 when the unit's plan holds a `refuse` claim, else 0; across observers (`ContestTally`), the observers whose plan does |
| `m4.rq.round.refused_nested` | Nested openings (under `--from`, not roots) at whose anchor the unit's plan refuses; across observers, distinct by (file, offset) |
| `m4.rq.round.refused_roots` | Root openings at whose anchor the unit's plan refuses; across observers, distinct by (file, offset) |
| `m4.rq.unplanned_waived` | `survey_unit` only: unplanned basis refusals left unclaimed (§11.2) |
| `m4.rq.round.unplanned_waived` | Across observers (`ContestTally`): the sum of the observers' `m4.rq.unplanned_waived`; a round with any is not refusal-free (WP-253 F5) |
| `m4.rq.shared_sites` | Across observers: claim sites two or more observers propose at |
| `m4.rq.contested` | Across observers: shared sites where their P0 proposals differ |
| `m4.rq.contested_h` | Across observers: contested sites where some observer's found declaration breaks H (its π is not its unit's σ), and that are not `contested_refused`. It does not establish that the contest comes from the break: an observer that agrees with another may be the one that finds the H-breaking declaration |
| `m4.rq.contested_refused` | Across observers: contested sites where some observer's found declaration lies under an opening (root or nested) its plan refuses (RQ-14 contests, kind 1) |
| `m4.rq.contested_unseen` | Across observers: contested sites, neither `contested_refused` nor `contested_h`, where some observer's outcome is `unseen` |
| `m4.rq.contested_side` | Across observers: contested sites of none of the kinds above where one entity is found on two sides |
| `m4.rq.contested_split` | Across observers: contested sites of none of the kinds above where the sides the observers' walks demanded (`Out` included) are not one side |
| `m4.rq.contested_view` | Across observers: contested sites of none of the kinds above (the demanded sides are at most one: same side, different view or route). `contested` is the sum of the six `contested_*` kinds |
| `m4.rq.x.body_sites` | Across observers: distinct owned macro-body sites whose P0 is `Spell` or `Reroot` (195-Ka §4) |
| `m4.rq.x.body_pins` | Across observers: distinct units the body sites' refusals would pin |

The `contested*`, `shared_sites` and `x.*` counters are the census tool's
(`ContestTally`, fed one observer at a time with `add_survey` and independent
of their order), and so are the across-observer values of the `round`
counters; every census output carries the `round` counters, zero or not; K1 writes no claim, so `reduce` has nothing of
them to compare until package K5 designs a wire form (design §2.9).

### 11.4 P0's outcome as a claim, and the ladder (K2, WP-249)

`plan_unit` runs the requalifier after `plan_blocks`
(`requalify::write_claims`, behind `Judge::Deferred`). The world π is built
from `plan_blocks`' claims before any requalifier claim is added (§11.2), and
a unit that breaks H fails the map (RQ-1). The rows are §11.3's; P0 is frozen
(RQ-3): this section reads each name's outcome at its anchor and the shape of
the name, nothing else.

- **RQ-5** Only classes D and N are ever edited; a class T row never.

For the anchor of a class D or N name with a claim site:

| P0 outcome | Claim |
|---|---|
| `keep`, `none` | `keep` over the claim site |
| `reroot` | `replace`: the root's own components written as `--to` (rung 1) |
| `spell`, the name written qualified (an entry link or `::`) | `replace` at rung 1 |
| `spell`, the name written unqualified | `replace` at rung 3 |
| `unseen` | `refuse(route_unseen)` |
| `split` | `refuse(found_split)` |
| `view_split` | `refuse(view_split)`: no order of the found set picks a view (Kiln §18.12.3) |

Under J0 (design 195-K §2.6) rung 1 writes the view's path from the first
component the name wrote below a namespace that is not the view's (the leader
`::` kept if written), and rung 3 writes `::` and the view's whole path. The
plan is uncertified (`m4.rq.uncertified`); clang 19 and `slip verify` judge the
applied image. A spelling §11.5 does not admit is `refuse` with §11.5's reason.

With `--site-ladders`, [WP-513](landed/migrate/WP-463.md#stringized-argument-offers-wp-513)
also offers a refused moving argument's spelling when its stringized
copies and all its landings are accounted for. The ordinary claim remains
unchanged. With `--judged-control`,
[WP-603](landed/migrate/WP-603.md) gives some sites that have no answer here a
spelling, and a directive its original text, and
[WP-885](landed/migrate/WP-885.md) gives one to an argument that is no string and to the
qualifier of a dependent name. Both modes also offer a spelling for some
`refuse(route_unseen)` rows: a qualifier after `.` or `->` that an instantiation can
look up again, by what the template's definition finds
([WP-567](landed/migrate/WP-567.md#the-proposal-from-the-definition-wp-630)).

**D-1, certify the selected spelling.** The table still fixes P0's initial
choice. Read a site's candidates in the order below. Begin with P0's choice
and continue with later candidates if needed. A numeric rung in the J0 table
above identifies a J0 spelling. The physical spelling sets its D-1 starting
rung. In particular, P0's existing full spelling with a leading `::` starts
at rung 4.

| Rung | Physical spelling |
|---|---|
| 0 | Keep the written name. |
| 1 | Replace the root component or components of the written path with `--to`, preserving the written suffix and leading `::`, if present. |
| 2 | Write a relative path supplied by Kiln for the destination and name. |
| 3 | Write the full recorded namespace path and name. |
| 4 | Write that full path with a leading `::`. |

Each candidate's identifiers, extents, paths and expected binding come from
Kiln records. The folded basis supplies the destination, ownership and rules
that map a moved key into the pre-image key space. Rungs that cannot be formed
from these inputs, or that fail the independent checks in §11.5 and §11.10,
are skipped. A refusal to certify lookup alone admits a provisional candidate
if its expected binding and exact physical range are known. The ordinary
refusals still apply to a site with no such candidate or expected binding.
Before certification, write a provisional candidate only to the judge
overlay. Only the residue decision can admit its site without a
certificate. Rung 0 can require a spelling obligation even though it
writes no replacement bytes.

A **site** is the canonical pre-image file and its content ID and half-open
byte range. Keep each required observer's ID and expected binding with the
site, including the name's role where Kiln distinguishes it. The exact edit
correspondence identifies the obligation's range in the resulting overlay.
The joined site has one spelling. Start with the highest rung required by
any reader and choose one candidate at that rung that meets the independent
checks for every reader. Candidates with the same bytes, and for an
insertion the same bound token, are one candidate, also when two readers
expect different entities of it. If several distinct candidates remain, order
their exact byte strings lexicographically. Try the first. Any retry advances
to a later rung. When no common candidate is available, advance past that rung.
Order and identity are independent of worker completion. Existing overlap,
group and claim-joining checks still apply to conflicts outside this choice.
The full-path rungs use the path of the recorded view without a reader's
relative starting context.

For the selected spelling, use one of two certificates:

- **C-plan** holds when the existing plan-time queries certify the binding
  of those exact bytes for all required readers in the current basis. The
  certificate applies to that spelling. The plan and final image still
  undergo their ordinary checks.
- **C-post** uses the existing verify parse of the provisional overlay.
  Each required reader must answer the site's obligation and at least one
  reader must answer. Every answer must match that reader's expected
  binding under the declared rules and ownership. A dependent answer needs
  Kiln's complete definition-time candidate record (KJ-1, Kiln WP-5210).
  See `verify.md` §10.2 for reader scope, attribution and the failure rules.

One judge pass verifies the joined provisional image for the folded basis.
All its outstanding spelling obligations are judged together. First apply
the ordinary pins and directive fallbacks for refusals without a common
candidate. Re-fold before parsing a provisional image so the edits use
the post-pin dispositions. Defer the candidate sites' pins during this
step. A preview still preserves the explicit edit groups and overlap
checks. It cannot become the final patch unless the exact judged image
also satisfies the ordinary indivisible reduction.

A refuted or unobserved site advances at most once per pass. If diagnosed
readers account for all missing answers at a site, that site is blinded
unless a physical diagnostic refutes its spelling. A blinded site keeps its
rung while another site advances and the judge can check the new image.
When the judge leaves the basis, any site still blinded returns to its
ordinary refusal and pin rule (§11.9). If a site exhausts its ladder and
pins, re-fold before rechecking the remaining eligible sites.

For an ambiguous lookup at an unchanged name, the exact parse can supply
Kiln's declaration candidate notes. When exactly one candidate lies in an
edit, the other candidates must be on unchanged bytes. If the edited
candidate lies inside a standalone guarded directive pair insertion,
add the original directive to the WP-361 fallback set and re-fold. The
reduction must identify one insertion and one original directive at
that site. If the insertion shares a span or has competing origins,
use the recorded pair subjects as pins. Match notes and carets only
against the attempt, observer, image and file contents that produced
them. Require a fresh parse of the re-folded image from every known
reader of the affected file before applying it. If the fresh parse fails
or cannot be obtained within the pass budget, withdraw the trial fallback
and re-fold with the recorded pair subjects pinned. A diagnosis in a
reader of another file does not veto the pair recheck.

Avoid parsing again solely for byte-identical candidates when the proof inputs
are also identical. A previously confirmed site stays at its rung while it
continues to confirm in the resulting overlay. Evidence for a different
overlay or basis is usable only when the existing verification identity
checks establish that all of that reader's proof inputs are unchanged.

`slip migrate run --judge-rounds N` takes a nonnegative integer. The default
is 4. It bounds the number of provisional verify passes for the invocation,
including passes of later folded bases. Zero uses C-plan alone. A judge pass
keeps the basis fixed and does not count toward the outer `--max-rounds` fold
limit. If no eligible rung or budget remains for a site without a certificate,
follow §11.9. The ordinary final verification may reuse the final judge pass
when the analyzed image and verification inputs are identical. Final
verification cannot spend another judge pass to admit a provisional spelling.

After the ladder has exhausted its certified choices and §11.9 has no
usable pin, §8.3 may admit the site as residue. The ordinary claim and its
reason remain available for the residue report. Admission keeps the site's
written bytes when there is no eligible candidate to emit. It starts no
new spelling attempt by itself. A proposed spelling that was not emitted
still blocks the plan unless its exact file and range are admitted as residue.

Class X (195-Ka §4): an owned name whose P0 is `spell` or `reroot` is
`refuse(macro_body)` (tier 2), `refuse(rebuilt)` or `refuse(crossing)`, by the
first component whose token `Sites::name_token` refuses, anchored at the
outermost invocation when the name came from an expansion, else at the range
the site check gave; a name in a read-only file is the fold's (`h_ro`).
Counted `m4.rq.x_refused_p0`. Class T: P0's edit is `refuse(tag_declares)`.
Classes L, O and A are never edited and take no claim under J0.

**A-applied** (RQ-24, 253r3 §4). A name whose walk trusted a using-shadow
because its using-declarator's edit would be written is
`refuse(shadow_declined)` when that declarator's claim is a refusal; a refused
name that is itself a using-declarator declines in turn, to a fixed point, in
the same round.

**The harness's link check** (WP-249 item 6). This is test code in
`relocate_render`, not a judge of the product. The harness treats a
rejection by this check as clang rejecting the image. It compiles each
observer to an object and reads each object's external symbols with
`llvm-nm-19`. It judges an image only where the pre image's objects link as
a shared object (undefined symbols allowed). The post image's objects must
hold the pre image's symbols one for one, in the same objects with the same
types, each either as it was or with the rule applied. The rule may be
applied only to a name that a pre object defines and that no `stay` target
names. An image that passes has the pre image's symbols relabelled, so it
links where the pre image does; it is not linked again. A symbol table says
which names an object defines and references, never which reference binds
to which definition. So the check finds:

- a definition renamed apart from a reference (a split);
- a reference to a name that no object referenced before;
- two names that became one (a fold).

It is blind to the following, and these are named limits: `slip verify`
judges each shape and rejects it
(`rq_link_oracle_blind_to_rebinding_verify_rejects`).

- A reference rebound to a symbol the object already references elsewhere.
  The table is the same before and after.
- Whose definition an inline (COMDAT) symbol is. A dependency's inline
  function emitted in an owned object counts as defined there, so its name
  is mapped.
- A type rebound inside a defined name. A moved function's parameter that
  named a dependency's `legacy::DepT` and now names its `acme::DepT` reads
  as the rule applied.

The check reads no relocations and no debug information.

**Named limit: a requalified dependent operand can change another
template's mangling (Kiln WP-4464).** clang uniques structurally equal
dependent types per translation unit, and the first spelling wins the
mangling. Requalifying `Y::g` in one template's `decltype(Y::g(T{}))` as
`legacy::Y::g` can therefore change another template's symbol, one that
writes the same type later, in that translation unit only. The result is an
ODR split when another translation unit instantiates that template too.
verify judges bindings, not manglings, so it does not see the split. The
product refuses these shapes today (`refuse(spell_rejected)` at the `Y::g`
site, `rq_wp4464_dependent_operand_refused`) only because Kiln records no
found entity for an unresolved call. If Kiln records one, that refusal
goes, and nothing in Slip would reject the split. The harness's link check
fails closed on the shape
(`rq_link_oracle_wp4464_first_spelling_fails_closed`). Removal: Kiln
WP-4464 (the spelling the mangler used for each dependent operand).

### 11.5 Admissibility and the written identifiers

- **RQ-6** A written identifier comes from Kiln (11.5), as structured pieces covering the whole name.

A `replace` covers the anchor's whole written name (its claim site), as
pieces: `Literal("::")` where the rung writes it, one `Identifier` (no key)
and `Literal("::")` per namespace component, and `Spelled { key, text }` for
the anchor, `key` the key id of Kiln's `written::origin` of the anchor's
entity (with none, an `Identifier` with no key, counted
`m4.rq.edits.unkeyed`). A verify obligation is answered by the reference
ending at the site's end (`spec/verify.md` §10.2).

**A using-declarator that names an overload set** (WP-469) is the one
exception: when the row's role is `UsingDecl`, its enclosing declaration is
a `Using`, and that using-declaration names more than one target or a
function or function template target (Kiln's `Ast::using_named`, read as
recorded, never derived in Slip), its anchor is an `Identifier` with no key
and carries no spelling obligation. The row's entity is the first target the
reader saw, and which members the set has depends on what the reader
included (a reader that does not include an overload's header sees one
target of the set), so one key would state, in some reader, a set that is
not the one the declaration names. The function clause is needed for that
reader. Nothing is weakened: what the set denotes is carried, before and
after, by verify's comparison (`spec/verify.md` §4) of the units that hold
it. The using-declaration is a unit, and each of its shadows a unit keyed by
its name and the key of its target (`spec/digest-kinds.md` §5.2,
`using_shadow`), so a target added, lost, or replaced by a same-named entity
elsewhere (a type of the same name beside the functions included) is a
finding of the unit that holds the using-declaration. Every use through it
digests the declaration it selects (`shadow_named` and the callee's key), so
a use whose selected overload changes is a finding of its own unit. A split
set is still refused by the walk (§11.3, a using-declarator reads every
route). Unchanged: a using-declaration of one class, variable or enumerator
(keyed); `using enum` and a using-directive (no `UsingDecl` row with a
`Using`); a member or inheriting-constructor using-declarator, whose anchor
is its class qualifier, not the `UsingDecl` row; an operator
using-declarator (its piece is keyed, below); and an anchor in a macro body
(tier 2), whose landings combine by key into one edit of the body.

Residue is recorded separately from spelling obligations. If an
uncertified candidate is available from the existing ladder and independent
placement checks permit it, the candidate may be emitted as residue. Its
bytes carry no certificate of the expected binding. Without such a candidate,
keep the site as written.

Until Kiln's KR-5 (the spelling of a view, design 195-K §5), the view's path is
read from Kiln's records (`redecl_context`, `primary_context`) and admitted by
`resolve_ns_path` (ledger rows 111 and 112):

- an inline namespace on the view's path the name did not write is never
  written and never written past: a spelling that would pass one is
  `refuse(inline_view)`, always, decided from Kiln's `is_inline` alone.
  Whether the name as written, or a shorter spelling, still names the same
  set is lookup (195-K §5 KR-5), never decided from the sides: the route the
  name binds through (an alias, a directive, a using-declaration) can move
  with the root (WP-249 fix round 1). Until KR-5 the refusal pins every
  declaration on the name's recorded routes and its holder, as
  `shadow_dead` (§11.9);
- a view through an unnamed namespace is `refuse(unnamed_view)`, never a
  dropped component (195-K §2.5 R4). What the judge may try all the same is in
  [WP-858](landed/migrate/WP-858.md) for an entity that moves, and in
  [WP-991](landed/migrate/WP-991.md) for one that stays and is not TU-local;
- a path `resolve_ns_path` does not resolve to the view (counterfactually for
  a moved view: `--to` and the names below the root) is
  `refuse(spell_rejected)` unless the out-of-line declarator query below
  admits it;
- an identifier anchor must be the file token `Sites::name_token` locates
  at tier 0. A namespace operator or literal-operator redeclaration or
  expression (`RefRole::Redecl | RefRole::Expr`) can instead use a
  `Qualified` route (WP-306, WP-766; `route_selected` is required when a
  single entity is bound, and skipped when spelling from the closed
  definition set). Its recorded range starts at the `operator` keyword
  located by `Sites::name_token` at tier 0 (plain code) or tier 1 (macro
  argument) and ends at the site's end; its terminal bytes are copied
  verbatim from Kiln's recorded range, preserving written spacing,
  alternative tokens, and comments without token walking. The operator
  piece carries the selected declaration's key when bound to a single
  entity, and is an unkeyed literal when spelling from the definition set.
  A class qualifier still anchors a member operator or conversion
  declarator-id, whose terminal spelling is kept. A middle component
  written by a macro makes the name class X (§11.4);
- the claim site must hold only the name's recorded tokens (each
  component's `range`, and the leading `::`) with a `::` and white space
  between them. Where each gap between Kiln's token ranges is 2 bytes long,
  the leading gap 2 with a leading `::` and 0 without, there is nothing but
  the `::`. For any other site Kiln's `qualified_name_gaps` is asked once
  (ledger row 110). If it answers `WhiteSpace` for every gap, the bytes on
  both sides of each `::`, whose place Kiln gives, are copied to the same sides
  of the same `::` of the replacement, counted from the last one, on every rung
  and at a head site. A replacement with fewer `::` has the rest at its first
  one, or before the anchor if it has none, in source order. So the replacement has every line break of
  the name, and each token from the anchor on keeps its line: a line that
  moved would change `__LINE__` and what is derived from it. A comment, a
  line splice, a part from a macro, any other token (the keyword `template`),
  and a site for which Kiln has no answer are `refuse(comment_in_name)`,
  since a respelling of the whole site would drop what is there
  ([WP-904](landed/migrate/WP-904.md)). The bytes are copied and never read
  for a decision; no token boundary is decided by Slip.

Candidate spellings come from Kiln records. The operator anchor check validates
the recorded source extent bounds and copies the terminal bytes verbatim.
For D-1, distinguish lexical and structural admissibility from certification
of the intended binding. An unresolved semantic lookup may defer to C-post.
A candidate still needs valid written tokens, an editable range, and any
required Kiln placement evidence. If `splice_keeps_tokens` returns false
or Kiln reports `qualifier_glues`, skip the rung. A missing placement fact
that prevents establishing valid edit geometry is a structural refusal.
A semantic refusal within an otherwise admissible placement may defer only
for the binding that the verifier can check. Macro ownership and the
restrictions on written components apply to both certificates.
The moved-view lookup can model cutting and re-homing all openings of one
namespace. When it refuses such a cut at a child opening, the exact judge
can instead check the written reference in the planned image. Every actual
opening edit and namespace cut still requires its own placement evidence.

For an out-of-line namespace definition at file scope, a moving view with
single-component source and destination roots may use Kiln's
`respell_out_of_line_in_place` after whole-namespace spelling refuses
(Kiln WP-4645, WP-317). The planned whole renames of the owning namespace's
lexical root openings supply the query. A wrapped or refused opening in
that moved view, or a rejected query, leaves `refuse(spell_rejected)`.
The returned path admits only the written declarator-id at that site.
Verification still compares the applied image's bindings, including calls
through ADL and qualifications through the old path.

Adding a leading `::` to a function or variable redeclaration or
specialization target requires an exact-site placement certificate, on
either side (WP-252). A type specifier and the new qualifier can parse as
one qualified name (`Expected<T> ::ns::f()` continues the type's
nested-name). The row 111 spelling never adds that `::` by itself.
A moving namespace declarator uses the path that WP-4645 certifies for
the selected openings at their written positions. Without an applicable
certificate, the spelling refuses `declarator_placement_unknown`
(WP-323). A member declarator whose class moves in a whole opening
rename uses WP-4688's `respell_member_declarator_in_place`. Its
unrooted certificate supplies the namespace path and the range before
the class name. The renderer requires that range to match its claim
prefix and preserves the class name, member name and return form. The
moved-member query applies to whole opening renames.

For a retained function or variable declarator that would acquire a leading
`::` in a single-component migration, Slip uses Kiln's whole-opening
query when W1 writes no wraps (WP-328). When W1 wraps an opening, Slip
supplies Kiln's WP-4710 query with every edited opening, including each
wrap's reopen chain, the member-boundary segments, and U1's added
using-directives (WP-329). At a shared offset a U1 pair belongs to the
segment selected by insertion side and rank. Missing segment coverage is
a map error. Kiln WP-4694 checks the exact declarator site in the projection.
The writer can use a certified bare rooted, unrooted, or parenthesized
form whose edit fits the recorded claim.

When a wrapped plan cannot supply a projection, the renderer refuses and pins
the movers of a paired directive on the declarator's recorded route when that
pair can be removed by a stay. Without those pins it asks Kiln's in-place
query as below, and refuses `declarator_placement_unknown` when that gives no
certificate. A refused opening defers the declarator's projection, or that
refusal, and its paired-mover pins until the opening's own refusal is cured. When
another site in the observer can already cure the round, defer paired-mover
pins and keep any independent pins at the declarator. A namespace-alias
respelling still prevents the projection.

A directive retarget prevents the projection for a retained declarator's
spelling (it may still give Kiln's keep-as-written verdict, below).
An operator using-declarator or a qualified identifier using-declarator in a
replacement list can use Kiln WP-5136's projection of a directive whose
entire nominee moves. Kiln certifies the complete post-image nomination
in the same session as any added directives. Slip requires the certificate
to match the written range, root qualification and components of the planned
edit. An uncertified retarget prevents this projection.

The projection can read an existing written using-directive by a
respelling (Kiln's `respelled_directives`). Each such directive needs an
exact tier-0 edit in the plan: a rooted pair, a rooted follower whose
nominee's moved counterpart is empty (`split_nominee_emptiness` is
`Empty`), or, when the plan writes no edit for the directive, a whole
respelling to the moved namespace (WP-263; `using namespace sys::fs;` to
`using namespace ::acme::sys::fs;`). That last case is admitted only when
Kiln's `split_retained_emptiness` of the nominee is `Ok(Empty)`. The other
answers (`Declaration`, `AddedDirective`, `Forwarder`) or a refusal leave the
directive without a required edit, and the projection refuses with
`DirectiveNomination`.

`Ok(Empty)` means that, across the observing unit, nothing of the nominee
stays in its retained part. That rules out a declaration of any kind, a
nested namespace opening, an alias, a directive, a forwarder, and a retained
opening, segment or reopening of the nominee itself, so the edited unit has
no retained namespace that a lookup could find. Kiln reads a directive as
nominating the moved namespace by this same proof. Slip makes no emptiness
or visibility decision of its own.

The edit replaces the whole written nomination, from its leading `::` or
first component to its last, with Kiln's certified spelling for the whole
nomination (`respell_admissible_projected` over all written components),
rooted. A nomination that is not contiguous tier-0 file text has no such
edit. A directive written by a macro, whole or in part, never reaches this
point: the directive classification refuses it first (`macro_body`, or
`crossing` for a macro argument), before any projected session forms. When
the refusal pins nothing, the run can withhold its readers under §8.3.
The macro keeps its written spelling.

The plan must deliver the edit as this directive's own claim. The claim
writes the same certified path over the same range and keeps the written
terminal. In a function body the nominal image lookup refuses the
nomination, and the claim writer asks the session in its place. At file or
namespace scope the ordinary claim keeps the directive, because its
written path still names the nominee in the whole-namespace view. When the
session requires the respelling, the claim writer replaces that keep with
it. A directive in a read-only file can need the edit, for example when the
file finds nothing through it and its nominee still moves whole. No claim
can write it there, so the session refuses and the site pins.

A directive the plan pairs, such as one at namespace scope whose nominee
keeps a member or is split, has an edit of its own. The pair keeps the
retained nominee visible, so the moved-nominee respelling does not apply.

Kiln WP-4731 can certify that an unqualified function or variable
redeclaration with C language linkage denotes the same entity in the
projection. The writer keeps the identifier when the certificate's
declarator-id exactly matches the claim and the identifier has an original
binding key. `migrate run` counts it as `rq_retained` and carries that key
as a spelling obligation at the identifier's post-image range. The keep
emits no replacement.

Without a projection (a multi-component rule, a directive retarget, a
namespace-alias respelling, or a wrapped plan that cannot supply one), a
retained function or variable declarator that would acquire a leading `::`
asks Kiln's `respell_out_of_line_in_place` at its written position, with the
planned whole renames of the moved root openings of its namespace, as a moving
one does (WP-252). The returned path is written after `::`; any refusal,
including a declaration that is no member of that namespace, refuses the
rooted spelling `declarator_placement_unknown` (a spelling of another rung
can still serve the site, as the written `remarks::make` of the WP-250
reduction does). Kiln WP-5408's verdict
`RequalReason::Unchanged(UnchangedDeclarator::CLanguageLinkage)`, from that
query or from the projection's rooted `respell_admissible`, is not a
refusal. When that refusal stands and the plan has directive retargets, the
plan's projection with its certified retargets (the one a using-declarator
uses above) is asked the rooted `respell_admissible` for this verdict alone:
it certifies no declarator spelling, so any other answer keeps the refusal.
The verdict says that an unqualified C-language-linkage definition outside
the renamed openings names the same entity as written (`[dcl.link]/6-7`), and
that a rooted declarator-id would remove its own binding.
`extern "C" { int c_var = 1; }` at global scope, with `legacy::c_var` declared
in the namespace, keeps its spelling: `int ::legacy::c_var = 1;` compiles but
drops the global binding `::c_var`. The keep is written as for WP-4731's
certificate when the claim site is exactly the identifier and the identifier
has an original binding key; otherwise the site refuses
`declarator_placement_unknown`. Slip reads no language linkage itself.

A head site's replacement is always led by `::` (H2), and Kiln has no
exact-site certificate for a head: the head of a function or variable
declarator that is not written rooted refuses `declarator_placement_unknown`
(WP-252).

### 11.8 Claims, votes and subjects

One claim per claim site: refuse over replace over keep, pins unioned. Two
readings of one site in one observer that need different text are no map
error and never one reading's text (WP-375):

- A site written in a macro argument (tier 1) gives one claim per observer
  by the rules of its landings (`spec/landed/migrate/WP-366.md` §3). Every
  reading of its bytes in that observer is a landing, a reading of the same
  bytes as plain code (tier 0) included: an X-macro file included under a
  macro and again as code. A tier-0 reading's `replace` is then written as
  one spelled piece like a tier-1 one, so readings that write the same text
  under the same key are one `replace` (rule 2) or agree rooted (rule 3),
  with `tiers` both bits and `votes` every reading (counted
  `m4.rq.t1.tier_unified`). Readings that need different text, or a reading
  never edited beside one that edits, are `refuse(uses_disagree)` pinned by
  the union over the readings (rules 1 and 4), noted `tier_clash <macro>`
  and counted `m4.rq.t1.tier_clash`.
- At a tier-0 site (a file included twice as code, in two lookup contexts),
  `replace`s with the same pieces are one claim; `replace`s that differ are
  one `refuse(uses_disagree)`, pinned by the union of their pins, `votes`
  their sum, counted `m4.rq.t0_clash`. No rooted unification is tried there,
  and a `replace` beside a `keep` is still the `replace`.

A `keep` at a site the block
plan already claims adds nothing; a `replace` there fails the map. A
`replace` is only made at the claim site of a class D or N row whose P0
proposes an edit (§11.4). A refusal names its pins as its subjects. A
`replace` names as its subjects the pins a refusal of the same name would
have by §11.9: the movers among the units of its holder and found
declarations, else the movers declaring a name it looked up (WP-295, D-A).
A `contested` site therefore pins them (§8.3): staying them takes the
`replace` away in the next round, and the site is kept. A `replace` can have
no such mover (its spelling can change because a namespace on its route
moves, a using-directive hop for one); it then names no subject.
Names written in a macro argument (tier 1) and in an owned macro's
replacement list (tier 2) are claimed once per site per observer over all
their landings: `spec/landed/migrate/WP-366.md` §3 and
`spec/landed/migrate/WP-373.md` §2 to §4 (tier 2 always rooted, and checked
against Kiln's `fates` before it is written).
A namespace-qualified operator using-declarator may have a multi-token
terminal in file text or in the same owned replacement list as its
qualifier. Kiln WP-5230 checks the rooted qualifier against the plan's
namespace projection and the complete introduced set. The same check applies
to a qualified identifier using-declarator in a replacement list. For a body
claim, Kiln's `placement_certificate` must cover the exact written body range
and certify every landing. The edit copies the terminal bytes into the
existing keyed spelling obligation. The body fates and the observer join
must also admit the edit. A body placement refusal pins through §11.9.
A name whose anchor is an argument or a `##` result and whose namespace
qualifier is written in one owned replacement list is a head site: the
qualifier alone is respelled rooted, every landing agreeing, and carries a
head obligation (`spec/landed/migrate/WP-387.md`).
The tests check that no `contested` range or insertion site of a driven case
(`relocate_refusals`, `relocate_blocks`, `relocate_render`) is `pin none`;
that reaches only the cases where two observers contest a site (WP-295 review,
SF-3).

### 11.9 Reasons and pins

Reasons 40 to 50 (`spec/edits.md` §4.2): `route_unseen`, `found_split`,
`view_split`, `tag_declares`, `spell_rejected`, `inline_view`,
`unnamed_view`, `shadow_declined`, `comment_in_name`,
`directive_visibility_unknown`, `declarator_placement_unknown`.

- **RQ-11** A refusal pins by 11.9 in order; `pin none` is reported with the verdict.

Pins are movers only (a unit inside the root, π not `Out`, the basis does not
keep), in this order until non-empty: (1) the unit holding the name and the
units of its found declarations (for a name rooted by its spelling in a macro
body, the found units only, 195-Ka §4; for `shadow_dead`, `step_disagree`
and `inline_view`, the units of every declaration on the routes read, and
the holder, 253r2 §2.6; for a name P0 would edit that cannot be edited where it
is written, `crossing` or `pasted`, also the units of the carriers of its
argument-dependent routes' bringers, WP-398); then, for a refusal of a spelling
whose routes go through a directive U1 pairs, the movers of the units the unit
declares in the directive's nominee or below it, with the movers U1 keyed for
that pair (staying them keeps the namespace whole and the directive unpaired);
for a pair of the root, the movers of the units declared in the root openings
that hold the namespace the name's leader names under the root, so the plan
does not split them and that namespace is not opened in the movers' part (no
U1 keys: they sample the root), WP-398; (2) the `post` side of a `Changed` verdict (K3; none
under J0); (3) every mover of the unit declaring a name the written name looked
up (Kiln's `lookup_names` of each component, from the anchor to the leader;
name equality, no lookup); (4) `pin none`, counted `m4.rq.pin_none`.

The final `pin none` sites are eligible for the budget in §8.3. A site
with one or more recorded pins does not become residue because those pins
failed to make progress.

After D-1 exhausts the rungs or the judge budget, apply this same pin order
using the site's recorded facts and refusal. Only an ordinary new pin or
directive fallback triggers another fold. A judge failure without an exact
site association supplies no pin and cannot spend residue budget. The
migration preserves the failure under the ordinary verification rules.
After the pin loop settles, an eligible located `pin none` can fall through
to D-3 (§8.3). Only the configured residue budget may admit that site. If it
does, use the lowest admissible unrefuted rung of the site's ladder if
available, or keep the original bytes as §8.3 permits. D-2 forwarders are
outside this decision.

### 11.10 Floor and placement

The requalifier writes no insertion: every `replace` is at a written name in
place, so nothing asks `placement_admissible`. The floor check (design
195-K §2.7, C-B) applies to the plan-time probe that models a paste. D-1
reparses a replacement at its original written site. If an existing query
would require floor or placement evidence to establish lexical or structural
admissibility, establish it before proposing that replacement. A C-post
certificate answers binding only.

Residue does not relax placement, group, or overlap checks. Keeping a
site as written requires the accepted edits to preserve that site's bytes.
If a necessary move would instead break the accepted edit geometry, the
ordinary refusal stands.

### 11.11 Counters (K2)

| Counter | Definition |
|---|---|
| `m4.rq.keep` | `keep` claims written (always present) |
| `m4.rq.edits.rung1`, `m4.rq.edits.rung3` | `replace` claims by rung (always present) |
| `m4.rq.edits.unkeyed` | `replace` claims whose anchor piece carries no key |
| `m4.rq.refused.<reason>` | Requalifier refusals by reason |
| `m4.rq.x_refused_p0` | Class X refusals of a P0 edit (195-Ka §4) |
| `m4.rq.pin_none` | Refusals with no pin (always present; on the suite only `inline_view` refusals whose route and holder all stay, WP-249 FR1, until KR-5) |
| `m4.rq.uncertified` | 1 under `Judge::Deferred` |
| `m4.rq.t0_clash` | Tier-0 sites whose `replace`s differ, refused `uses_disagree` (§11.8, WP-375) |
| `m4.rq.t1.tier_unified`, `m4.rq.t1.tier_clash` | Tier-1 sites also read at tier 0 whose readings are one `replace`; that refuse `uses_disagree` (§11.8, WP-375) |

For a D-1 migration report, include these counters with zero values as
applicable. The two certificate counts describe the final image. Pass and
site-attempt counts cover the whole invocation, including failed attempts and
discarded bases.

| Counter | Definition |
|---|---|
| `m4.rq.cert.plan` | Distinct final physical sites whose selected spelling has C-plan. |
| `m4.rq.cert.post` | Distinct final physical sites whose selected spelling needed and obtained C-post. |
| `m4.rq.judge.refuted` | Sum of the number of distinct physical sites refuted in each pass. |
| `m4.rq.judge.unobserved` | Sum of distinct physical sites unobserved in each pass. |
| `m4.rq.judge.blinded` | Sum of distinct physical sites whose missing answers in each pass all come from diagnosed required readers. |
| `m4.rq.judge.pre_pin` | Refusal classes that blocked provisional parsing until the next fold. |
| `judge_passes[].sites_by_class` | Joined physical sites counted by their ordinary refusal class in this pass. |
| `m4.rq.judge.passes` | Provisional verify passes started for this invocation. |
| `judge_unattributed` | Distinct observers in the final judged image with at least one determinate rejection that lacks exact association with a provisional spelling. Carry the observer IDs and original evidence. |

Each fold round's `judge_passes` array records the verify round and overlay
ID for each provisional image, its C-plan and C-post confirmations, refuted,
unobserved and blinded sites, ordinary refusal classes, and the IDs of
observers with unattributed rejections.
The per-pass confirmations describe that provisional image even when the
image is later discarded.

### 11.12 DU-1: names found through a using-directive path (WP-245, design 232r §3.4)

`slip_refactor::relocate::directives::directive_keep(path, name, referent_post,
capture) -> {Keep, R4, R3, Split, FailClosed}` decides one name whose Kiln row has a
using-directive path (`udir_path_status`, `spec_udir_path_status`; `spec/ast.md`
§18.16.4). It reads only the path's links (each link's side, the namespace it
inhabits and the one it nominates, both post-image), the name's context
(its side, form, writability and first identifier), the referent's post-image
namespace and the capture set; it calls no lookup and rebuilds no link.

- `Absent` (no directive on the way): `Keep`, DU-1 does not apply.
- `FailClosed` (a path exists that Kiln could not verify): `FailClosed`, a
  refusal with its own cause `path_fail_closed` (as the requalifier's, §11.3),
  never kept and never requalified on its strength.
- `Complete(D₁…Dₙ)`: the name is **kept** iff
  1. every link under the rule root ends on the side of the name's context
     (232r Rule C, positional: a directive stays iff its text stays; a link above
     the root is not relocated and always applies);
  2. `Dₙ` nominates, post-image, the referent's post-image namespace;
  3. each `Dᵢ`'s nominee post-image is the namespace `Dᵢ₊₁` inhabits post-image
     (the chain still holds; stricter than 232r §3.4, which leaves it implicit);
  4. the first identifier is not in capture(F) (a declaration of that name in a
     namespace enclosing the context post-image would be found first).
- Otherwise `R4` (an unqualified name: written whole from the global namespace),
  `R3` (a qualified name whose scope holds the directive), or `Split` for an
  operator or a name that cannot be written (a macro body, a referent with no
  spellable name), which is a refusal with the cause `operator_split`
  (`DirectiveKeep::refusal`).

The reference render (`relocate_render.rs`) applies it to every unmarked name
with a path. No engine path calls it yet: it is the R2(c) arm design 195-K's
requalifier is to call.

## Tests

- `crates/slip_model/tests/migrate.rs` — reader guards and round trips for
  `FactBlob`, built-in fact kinds `1..=7`, `32` and `33`, unknown future fact
  kinds (`8..=15`, `29..=31`, `>= 34`), shard sections 40 (`facts`) and 41
  (`consulted`), `BasisRoot` (`BASI`), all four basis parts, `Policy::parse`,
  `BasisLookup`, and unlisted section ids `35..=39`.
- `crates/slip_model/tests/migrate_survey.rs` — round trips and per-field reader
  guards for all 13 WP-192 survey fact kinds (`16..=28`) plus forward
  extensibility (`8`, `29`).
- `crates/slip_model/tests/pins.rs` — binary/JSON round trips, byte
  preservation when absent, and a reader-guard row for every field of shard
  section 46 (`pins`) and edit-set section EDTS 3 (`pins`), including subject
  membership and missing-section-46 enforcement when section 41 is present.
- `crates/slip_reduce/tests/fold.rs` — fold engine unit tests, fixed-point S7
  chains, `S4Adl` and `adl_hold` post-fixpoint guard tests (`adl_hold_*`),
  S8 declaration and reference seeds and shared-file vouching (Design 11 T5),
  pluggable `FoldRule` extensibility, `basis_stale` checks, consulted-entry
  negative-lookup remapping, and the 2,400-shard / 3,000-blob cost-guide
  benchmark plus lazy per-file part loading verification.
- `crates/slip_reduce/tests/survey.rs` — 12-section report unit tests (text and
  `slip.survey.v1` JSON), census aggregation (`slip.census.v1`), closure mover
  filtering, cross-observer S2 exclusion, uncovered intersection, and content
  digest rejection for WP-192 blobs.
- `crates/slip_reduce/tests/pins.rs` — multi-observer pin-set join in
  `reduce`, absorbing `pin none` in both observer orders, absent vs empty
  distinction, unselected-subject refusal/pin dropping, and EDTS 3 omission.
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
- `crates/slip_refactor/tests/relocate_blocks.rs` — M4-M1a block disposition
  and rename tests, W1–W4 and SF2 probes plus adversarial variants, owned vs
  read-only macro body votes/refusals, crossing refusals, two-observer identical
  claims, consulted negative-lookup remapping, and the in-process migration case
  driver (`tests/common/migrate_driver.rs`).
- `crates/slip_refactor/tests/relocate_requalify.rs` — §11: the world
  (`rq_world_*`: all movers, an unwired mixed run, linkage blocks, nested
  openings, out-of-line members and hidden friends, H failing the map, an
  insertion claim, a macro-written opening and a `replace` at any site but a
  root's tier-0 name token failing the world closed), one `rq_row_class_*` per
  class of §11.3 (a rebuilt file's rows included) with P0 outcomes (`c1`,
  `c1b`, a using-shadow), the class order, the walk's lexical start side
  and its leader rules (`::`, a two-component rule), an `Out` found side,
  `Split`, the spell's view (`ViewSplit` across namespaces, one namespace over
  two openings), the X, L and A rules on a macro-spelled qualifier, an
  unresolved member and a definition set alone, a `keep` beside the root's
  `replace`, the `c1` shapes without a mover, counters, the shared-header contest tally, contests from
  a forward declaration breaking H, and `contested_h` as any observer's
  break. RQ-14 (`rq_name_*`): the anchor (nested namespaces, an alias, a
  class then a member, none, a split), prefix rows without a site, a
  declarator name as D, a namespace terminal as D, a template argument as a
  name of its own, a fork as unclassified, and 0 contests from include order
  (owned openings included, a mixed opening beside one of all movers);
  contest kinds (`rq_contest_*`, `rq_contested_refused_round_redeclaration`),
  body sites (`rq_x_body_site_counters`), a dependent designator, a macro in
  the middle of a qualifier, and H skipping implicit members (a CTAD, a
  namespace-scope anonymous union). RQ-15 to RQ-18 (design 253r FR1): the
  walk on hand-built events (`rq_walk_*`), a qualified or global lookup
  through a using-directive as `unseen` (both shapes, a prefix component
  included), an unqualified one on the holder's side walked and on another
  side a hold gap (`rq_unqualified_udir_*`), a direct find beside a directive
  (`rq_route_direct_hides_directive_reroot`), aliases as steps (`rq_alias_*`,
  `rq_name_anchor_alias`), inline namespaces in the contest key and a true
  split (`rq_contest_inline_namespace_*`), `found_refused` through a linkage
  block and over any found declaration, a read-only macro body, base and
  specialisation targets after an earlier anchor, a waived refusal's round,
  and the bug class's variants (`rq_walk_route_declaration_variants`). The order
  of `found()`'s sources (complete routes, the definition's set, the row's
  record; incomplete routes unknown), class A's three sources, the holder rule
  and the view rule are pinned on hand-built rows in `requalify/rows.rs`, since
  no parsed row isolates them.

## Open questions

- When WP-150 stage 3's ownership join lands on `main`, `ownership` folding in
  `slip_reduce::fold` can consume the shared join helper directly without
  changing `FactBlob` or shard section 40.
- S5 (destination collision detection) and later extensions will plug into
  `FoldRule` and add fact kinds `>= 8` in later M4 packages without altering
  the formats specified here.
