# verify — comparing digests under declared changes

Status: draft (M1). Implemented by `slip_verify` (the comparison: pure, no
front end, no I/O) and by the verify job of the worker (`slip_digest` over
the post-image). Digests, units, keys and groups are defined in
[digest.md](digest.md); this file defines what is compared with what, what
"verified" means, and what a mismatch reports. Design rationale:
[03-equivalence.md](../docs/design/03-equivalence.md).

`slip_verify` and `slip_digest` are Slip's trusted base. Nothing that
produces edits is trusted: a transform, the reducer, the spelling of a name
and a repair can each be wrong, and verification is what catches the
result. So verification takes nothing from them except the **declared
changes** of §2, which are small, are data, and are printed in the report.

The digest reads local ownership, deferred exception specifications and
constructor initializer records under [digest.md §4.3](digest.md) and
[digest-kinds.md §§9.5 and 11.2](digest-kinds.md). A previously
indeterminate unit for which those records now suffice is compared as
an ordinary determinate unit. The same comparison applies to each
content-keyed declaration and its operand unit (§2.4 of `digest.md`).
No agreement of indeterminacy causes is evidence of equality (WP-475).

**Constructor completeness assumption (WP-504).** Under Kiln
`spec/ast.md` §8.6, a valid constructor definition with a body and no
`PatternMemInits` record supplies the complete resolved list, including
implicit initializers, only if its ctor-initializer has no error. A body,
a clear `INVALID` flag and a nonempty list together give no such assurance.
Slip requires zero error diagnostics for the whole translation unit
on each side. Both `map_unit` and `map_unit_owned` skip the digest walk
on diagnosed units. A diagnosed image provides no digest for comparison,
even if both lists have the same entries. This applies to the strict
stream and to the tree comparison alike.

## 1. The claim

For one observer, with pre-image `A` (the subject as planned) and post-image
`B` (the subject with the edits applied):

> `B` is the same program as `A` except that the entities the rules name
> have the names the rules give them, and except for the units the
> exemptions list.

"The same program" is the equality of unit sets of `digest.md`: every
entity present in one is present in the other, with the same key after
mapping and the same digest. It is checked per observer. A run is verified
when every observer is (§7). What per-observer verification cannot show is
§8.

A second, weaker claim sits beside it (WP-342, WP-350; §4 step 5): an
observer that is not `verified` is **`verified-by-outcome`** when its only
findings are substitution units (key kind 34) that Kiln declares it did
not record in full, or operand units (key kind 35) whose only gap is a
specialisation row Kiln declares it missed inside a discarded
substitution, present in both images with equal recorded evidence. It claims
behaviour: every unit code generation reads compares equal, and no emitted
entity is on one side only. It does not claim the names inside the
substitutions Kiln did not record (§8). The two claims are counted apart
everywhere and never summed; `verified` keeps its meaning.

### 1.1 Closed-world premise

A closed-world plan declares that its observers include every translation
unit that can include or import the run's owned files (`migrate.md` §1.1).
Verify uses that declaration only if the full stored observer set is
selected and can participate in comparison. A plan exclusion for a
compilation, an omitted observer or an observer that cannot be compared
withholds the closed-world exemptions for the run. The report gives the
declared premise and its availability.

The premise extends step 2r to selected changes of found sets in owned
files. Every instantiated selection still compares in both images. When
the full run records no instantiation at an eligible owned site, the
outcome tier can accept the site while listing the difference (§9.3).
`--strict-patterns` requests the open-world comparison and outcome rules
for this run. The report still states the stored declaration and reports
the premise as ineffective.

**What the premise is for, and what happens without it.** If a unit
outside the run instantiates a template of the run, the edit can change
what that unit does, with no error from a compiler and no finding here.
Two forms are known, both tested
(`crates/slip_cli/tests/migrate_run/wp526.rs`, the tests named
`known_limit`):

- *A stringized argument whose bound is read* (WP-526). In the outside
  unit the template's type parameter selects an overload that deduces the
  length of `#x`. The name in the argument is shorter after the move, and
  the unit goes from 24 to 22. The site is listed when no observer of the
  run instantiates the template (§9.3). When one does and its call decays
  the literal, nothing is listed, and the outside unit can change all the
  same. A branch that no configuration of the run compiles is outside the
  run too, also in a file the run reads.
- *A lookup by the namespace of an argument's type*. The outside unit adds
  an overload to the old namespace. The moved type no longer leads there,
  and the unit goes from 50 to 7. No observer has a record of it, so
  nothing is listed.

With the outside unit in the run, the first form is a finding of that
unit and the edit is refused. A unit in an owned directory that the run
does not read stops `migrate run` (`closure_gap`), unless it has no
command in the compilation database and `--unobserved` names it. Such a
unit is outside the run, and can change in the same way.

## 2. Declared changes

```
Declared := rules:          list<Rule>            digest.md §3.4; sorted by (parent, kind, name, disc), no two with the same
            changed:        list<KeyId>           units whose digest may differ
            created:        list<KeyId>           units that may exist only in the post-image
            removed:        list<KeyId>           units that may exist only in the pre-image
            kept:           list<KeyId>           version 2: pre-image entities that stay where they are, on purpose, under rules that move their neighbours; every one is proved (§9.2, WP-220 fix round 2)
            files:          opt<Ownership>        version 2: the run's files (`spec/edits.md` §2.1); required when `rules` is not empty. Version 3: with `rebuilt`
            existing:          list<KeyId>            version 4 (WP-144): owned program-wide entities and whole namespaces already in a rule's target (§2.1); strictly ascending
            existing_local:    list<ExistingLocal>    version 4 (WP-144): owned local entities already in a rule's target, by (key, file); strictly ascending
            tokens:            list<Token>            version 5 (WP-154): post-image dependent name tokens respelled from `was` to `now`; sorted by (file, lo), non-overlapping
            existing_openings: list<ExistingOpening>  version 6 (WP-223): pre-existing empty owned namespace openings already in a rule's target, by (key, file); strictly ascending; presence-only, written by `slip declare` only from `enumerate` (§2.1)

ExistingLocal   := key: KeyId, file: bytes        canonical absolute subject path, as an `Ownership` entry is
ExistingOpening := key: KeyId, file: bytes        canonical absolute subject file path (not `/`)
Token           := file: path                     post-image subject path: canonical, not `/` (`spec/edits.md` §2.1)
                   lo:   uv                       byte range `[lo, hi)` of the token in that post-image file; `lo < hi`
                   hi:   uv
                   was:  bytes                    plain identifier (`spec/edits.md` §4.2): spelling before the edit
                   now:  bytes                    plain identifier: spelling after the edit; `now.len() == hi - lo`, `was != now`
```

`kept` and `files` are version 2 of the container (WP-110); a version 1
`DECL` is read as one with `kept`, `existing`, `existing_local`, `tokens`
and `existing_openings` empty and `files` absent, and a version 1 `DECL`
with a rule is refused. `kept`, `existing`, `existing_local`, `tokens`
and `existing_openings` are sorted and have no duplicate, like the other
lists. `files` is part of the rule table's identity (below).

Each list is sorted and has no duplicate (rules by the bytes of their
encoded `(parent, kind, name, disc)`, keys by their bytes, `existing_local`
and `existing_openings` by `(key, file)`, `tokens` by `(file, lo)` with
no shared byte); a key may be in more than one of the exemption lists and
in `kept`, except that a kept key is in neither `removed` nor the keys a
rule produces (row 3a). Every `KeyId` is in the key space of the pre-image: for an
entity a rule renames, the key it had before. The container form is kind
`DECL`, versions 1 to 7 (one required section `declared`, id 1, holding
this record); its JSON rendering follows `spec/model.md` §10, with
members `rules`, `changed`, `created`, `removed`, in version 2 `kept` and
`files` (`null`, or `{"owned": [...], "readonly": [...]}`, each path in
the form of `spec/model.md` §10 for bytes), in version 3 `"rebuilt"`
inside `files`, in version 4 `"existing"` and `"existing_local"`
(`[{"key": …, "file": …}]`), in version 5 `"tokens"` (`[{"file", "lo",
"hi", "was", "now"}, ...]`), and in version 6 `"existing_openings"`
(`[{"key": …, "file": …}]`). `files` is encoded as `opt` of the record
`owned: list<bytes>, readonly: list<bytes>` (plus `rebuilt: list<bytes>`
in versions 3 to 7, which may be empty in versions 4 to 7).
Version 7 uses the version 6 layout. Its version tag binds every
`changed` key to the edit set's places (§2.2, WP-470). The tag is
covered by the container id and survives dump and undump. A writer
uses version 7 for site-scoped changes, otherwise version 6 iff `existing_openings` is not empty (WP-223), else
version 5 iff `tokens` is not empty (WP-154), else version 4 iff
`existing` or `existing_local` is not empty (WP-144), else version 3 iff
`files.rebuilt` is not empty (WP-118), else version 2; `dump` and
`undump` keep a file's version, so a version 1, 2, 3, 4 or 5 file's
rendering keeps its version and members.
`files`, `existing`, `existing_local` and `existing_openings` are part of
the rule table's identity. `rules_id` is:

- `H("slip.rules.v1", rules)` when `files` is absent;
- `H("slip.rules.v2", rules, owned, readonly)` when `files` is present,
  `rebuilt` is empty and all three `existing` lists are empty;
- `H("slip.rules.v3", rules, owned, readonly, rebuilt)` when `rebuilt` is
  not empty and all three `existing` lists are empty;
- `H("slip.rules.v4", rules, owned, readonly, rebuilt, existing,
  existing_local)` when `existing` or `existing_local` is not empty and
  `existing_openings` is empty;
- `H("slip.rules.v5", rules, owned, readonly, rebuilt, existing,
  existing_local, existing_openings)` when `existing_openings` is not
  empty

(rules as `list<Rule>`, each list of paths as `list<bytes>`, `existing`
as `list<digest>`, `existing_local` as `list<ExistingLocal>`,
`existing_openings` as `list<ExistingOpening>`). `tokens`
is not part of `rules_id` (it is not a rule); a verify shard names the
`DECL` container it was made with (`Binding.declared`, §9.1), whose
content id covers `tokens`. **A container with tokens is bound to one
post-image**: each token names a byte range of a post-image file, so the
container cannot be reused across a different post-image (on another image
a range that does not match a dependent entry's name token is inert, never
wrong). `tokens` does not require `rules`, `files` or `existing` to be
present. A whole-entity `DECL` with no `existing_openings` has the exact bytes and
`rules_id` of version 2, 3, 4 or 5; a reader reads versions 1 to 5 as
`existing_openings` empty, versions 1 to 4 as `tokens` empty and
versions 1 to 3 as both `existing` lists empty.

**The reader's checks**, in this order, each with its message; a binary
reader reports `Malformed` at the offset named, a JSON reader at the path
(`crates/slip_model/tests/declared.rs` has one test per row):

1. The rules are strictly ascending and admissible (WP-022: an invalid
   name, `two rules with one (parent, kind, name, disc)`,
   `rules are not strictly ascending`; at the later rule), and no two
   produce one key (WP-111 review F1: `two rules produce one (parent,
   kind, name, disc)`, at the later rule of the pair whose produced key
   is least, after the order of every rule is checked).
2. `changed`, `created`, `removed`, in that order:
   `<list> is not strictly ascending`, at the later key.
2a. In version 7, an empty `changed` list gives
   `a site-scoped declaration needs changed keys` at its count
   (`sections.declared.changed`).
3. `kept is not strictly ascending`, at the later key.
3a. (WP-220 fix round 2) A kept key says its pre-image entity stays,
   keyed as it was (§9.2), so it contradicts two other declarations; at
   the first kept key (`sections.declared.kept[i]`) that does:
   `a kept key is also in removed` (the post-image may lack it), then
   `a kept key is the key a rule produces` (`H("slip.key.v1", kind,
   to_parent, to_name, disc)` of a rule: the entity the rule maps onto
   it cannot also stay, as `kept legacy` beside `relocate legacy => acme`).
   `kept` with `created` (what a `placed` line writes, §2.3) or `changed`
   is legal. Then `kept without a rule`, at `kept[0]`: with no rule
   nothing is mapped and no walk counts rule use (§9.1), so the list says
   nothing the comparison does not, and a second encoding of the empty
   claim is refused (as `existing without a namespace rule` is).
4. `files`, as a transform request's ownership (`spec/edits.md` §2.1,
   `spec/landed/edits/WP-060.md` §3), with its messages and in its order:
   `owned is empty` (at `owned`); `not a canonical absolute path`,
   `owned is not strictly ascending` (at the entry); the same two for
   `readonly`; `a readonly entry is also in owned` (at the `readonly`
   entry); then for `rebuilt` (versions 3 to 5): the same two rows,
   `a rebuilt entry is /`, `a rebuilt entry is also in owned`, `a rebuilt
   entry is also in readonly` (at the `rebuilt` entry); and (version 3
   alone) `a version 3 container has no rebuilt entry`, at the list, or
   **at the `files` tag** when a version 3 container has no `files` at
   all (versions 4 and 5 may have empty `rebuilt`); `a version 2 container
   has a rebuilt entry` for a value in memory written as version 2.
4a. `existing` and `existing_local` (WP-144): `existing is not strictly
   ascending` (at the later key); for each entry of `existing_local`,
   `not a canonical absolute path` (at the entry's `file`) and
   `existing_local is not strictly ascending` (at the later entry);
   (version 4 alone) `a version 4 container has no existing entry` (at
   `existing`, for a version 4 container with both lists empty; version 5
   may have both empty); `a version 2 container has an existing entry`
   and `a version 3 container has an existing entry` (for a value in
   memory checked against version 2 or 3); and `existing without a
   namespace rule` (at `existing` or `existing_local`, when either list
   is not empty and `rules` has no rule of kind `namespace`: the lists
   then say nothing, and a second encoding of one meaning is refused, as
   `files without a rule` is).
5. `a version 1 container has a rule`, at the first rule.
6. `rules without files`, and `files without a rule`, at `files` (its
   tag byte). `files`
   is present exactly when the rules are not empty: with no rule nothing
   is mapped and the files are not read (§2.1), so a second encoding of
   the empty table, with another `rules_id`, is refused rather than
   given a meaning.
7. Each token of `tokens` in turn (version 5, WP-154 §5.1), at the
   token (`sections.declared.tokens[i]`): `not a canonical absolute path`
   (including `/` which is not a file); `lo is not below hi`; `was is not
   a plain identifier`; `now is not a plain identifier`; `now is not hi -
   lo bytes long`; `was is now`.
8. `tokens` order and disjointness, at the later token
   (`sections.declared.tokens[i]`): `tokens are not strictly ascending`
   by `(file, lo)`, then `two tokens share a byte` (`prev.file == cur.file
   && prev.hi > cur.lo`).
9. (version 5 alone) `a version 5 container without a token`, at the
   `tokens` count (`sections.declared.tokens`; version 6 may have `tokens`
   empty); and for a value in memory written before version 5, `a
   container before version 5 has a token` at `tokens[0]`.
10. `existing_openings` (version 6, WP-223): `existing_openings is not
   strictly ascending` (at the later entry, by `(key, file)`); for each
   entry, `not a canonical absolute path` (at the entry's `file`,
   including `/` which is not a file); (version 6 alone) `a version 6
   container has no existing_openings entry` (at `existing_openings`);
   for a value in memory written before version 6, `a container before
   version 6 has an existing_openings entry` (at `existing_openings[0]`);
   and `existing_openings without a namespace rule` (at
   `existing_openings`, when non-empty and `rules` has no rule of kind
   `namespace`).

A value made in memory may hold rules and no files; `validate` refuses
it (rows 3 to 6), and so does the writer's debug assertion.

With all four lists empty the claim is plain equality. That is the check of
corpus invariants (a) and (b).

### 2.1 Rules

A relocation "the entity with key `K = (parent, kind, name, disc)` is now
`(parent', name')`" is declared as the rule that **undoes** it:

```
Rule { parent: map(parent'), kind, name: name', disc,  to_parent: parent, to_name: name }
```

where `map(parent')` is the new parent as the walk maps it under the rules
that undo the relocations made before this one (`parent'` itself if no
rule reaches it; `root`, `c_linkage` and `builtin` map to themselves). The
walk applies each rule to a key whose parent is already mapped, so a rule
for a member of a relocated parent names the parent as the parent's own
rule maps it; `slip declare` makes it so by mapping a `relocate` line's new
parent under the lines above it (§2.3): a line whose new parent another
line relocates comes after that line
(`crates/slip_digest/tests/rules/parents/mapped-parent`, and
`mapped-parent-reversed`, whose lines in the other order give differences). Both parents of a rule are `Parent`s
(`digest.md` §3.4). The walk of the
post-image applies the rules bottom-up (`digest.md` §3.4), so the relocated
entity, its members, and every type and signature that mentions it are
written with the keys they had in the pre-image, and the comparison below
needs no map.

- A rule is applied to an entity at most once; rules do not chain. Renaming
  `f` to `g` and `g` to `f` in one run is two rules.
- **One way to each key** (WP-111 review F1). No two rules of a table
  produce one key, `(to_parent, kind, to_name, disc)`, and no rule
  produces the key it matches (`parent == to_parent`, `name == to_name`:
  it changes nothing). Two producers of `K` say that two entities of the
  post-image are both the pre-image's `K` (one entity renamed twice, a
  namespace split in two by two namespace rules); with them an entity
  that reaches `K` through one rule is `via` of that rule and is counted
  in no count of the other, so two observers that disagree about it are
  both silent (§9.2). An identity rule beside a rule that produces its
  key is the same case. So `RuleTable::new` refuses a table with two
  producers of one key (`RuleError::SameProduced`, naming both), and so
  does the reader of every container that holds a table (row 1 above),
  in the trusted base, since a table also comes from a transform's
  `expect_renamed` and not only from `slip declare`; `Rule::refusal`
  refuses an identity rule (`RULE_IDENTITY`). A table has at most one
  rule that produces a key (`RuleTable::produces`). A namespace split in
  two is declared per member or per nested namespace (§2.3).
- **Namespaces merge.** A rule of kind `namespace` may give its entity the
  key that another namespace of the post-image has: `acme` mapped to
  `legacy` while `legacy` still exists for the entities that stay in it.
  That is one rule beside a namespace that no rule maps, never two rules
  of one target, which "One way to each key" refuses.
  The two are then one unit (`digest.md` §3.4); if their digests differ
  there are two units with one key, and the comparison reports it (§4).
  For every other kind, two entities with one mapped key are a collision
  and both are indeterminate.
- Rules match in mapped terms. After `acme` is mapped to `legacy`, a rule
  with parent `legacy` matches members of either namespace. A rule that
  renames a relocated member to a name that a staying member of the old
  namespace has therefore collides, and is reported, although the edit may
  be correct ("Open questions").
- **An unnamed class is named by the plain name.** An unnamed class or
  enumeration named for linkage by a typedef, or by its first declarator
  (`digest.md` §3.3), has `unnamed_by` the name as written in the
  post-image, not as a rule maps it: a rule that renames the typedef does
  not rename the class, which needs a rule of its own, from `unnamed_by`
  the new name to `unnamed_by` the old one
  (`crates/slip_digest/tests/rules/unnamed/typedef-renamed-no-class-rule`,
  `typedef-renamed-with-class-rule`; native rename makes that rule,
  `edits.md` §9.2).
- **No rule matches a specialisation.** A rule of kind `specialisation`
  or `partial_specialisation` is refused (`RULE_ON_SPECIALISATION`): a
  specialisation's key follows its template's (`digest.md` §3.4), and the
  rule would key it apart from its template, saying that a use of one
  template's specialisation is a use of another's
  (`tests/rules/wrong/named-only-spec-reparented-defined-templates`,
  `named-only-spec-reparented-relocate-form`: before, both equal). A
  member of a class template's implicit instantiation is the same: its
  key follows the pattern member's, and a rule that matches the member
  itself makes its key indeterminate (`tests/rules/instantiated/`).
  And a part of a unit: a rule of kind `resolved`, `default_argument`,
  `substitution`, `operands` or `nominee` is refused (`RULE_ON_PART`): its
  key's parent is its owner's mapped key, and its name a property, a
  parameter index, a substitution's kind (`spec/digest.md` §2.5,
  WP-267), `operands` or an ordinal, which no edit renames apart from the
  owner.
- **No rule moves an entity into or out of the unnamed namespace by
  renaming a namespace.** A rule of kind `namespace` whose `name` is the
  unnamed namespace's and whose `to_name` is not, or the reverse, is
  refused (`RULE_UNNAMED_NAMESPACE`): the namespace's members change
  linkage (below)
  (`tests/rules/wrong/unnamed-namespace-renamed-to-named`,
  `named-namespace-renamed-to-unnamed`,
  `named-namespace-merged-onto-unnamed`: before WP-103, all equal, with
  internal symbols made external or the reverse). Since WP-113 the
  comparison finds every such relocation of a namespace with members
  (each member's row `enclosing` differs); the refusal is kept because it
  says why when the rule is declared, not after a run. The one correct
  transform it refuses is the rename of a namespace with no member that
  has a row (`namespace { }` to `namespace foo { }`), which changes no
  symbol (`spec/landed/digest/WP-113.md`, item 6).

These, and the identity rule of "One way to each key" above, are
refused in one place, `Rule::refusal`
(`crates/slip_model/src/keys.rs`), and every table records the first rule
it refuses when it is made (`RuleTable::refused`), whichever way: by
`RuleTable::new` or by the reader of the declared container. The
container's encoding still admits such a rule (it is a well-formed
`Rule`); what refuses it is the use: a resolver (`slip declare`, §2.3)
must not make a table that holds one, and the walk keys nothing under
such a table, so every unit of the post-image is indeterminate
(`key/refused-rule`) and nothing verifies.

**Rules rename owned entities only.** A run has files it may edit,
files the build writes again, and files of neither kind
(`spec/edits.md` §2.1; `Declared.files`). A rule that says "`acme` is
what `legacy` was" is a claim about the code the run compiles from
source; the dependency's code was not edited, its binaries were not
rebuilt, and whatever it declares has the name it had. **A rebuilt
file is not a read-only file anywhere in this section**: its
declarations are no reason for an entity to be a dependency entity, it
passes nothing on along an include chain, and a name token spelled in
its macro body is not a dependency's. Entered through a read-only
file it is read-only for that inclusion, as an owned file is. One
exception, per declaration: **a declaration of an entity with C
language linkage that lies in a rebuilt file lies in a read-only
file** (the entity is then a dependency entity; its holders are
routinely no C++ translation unit of the run, §8, and a generator
Slip does not see writes the name). The table of every sentence is
`spec/landed/verify/WP-118.md` §2; a sentence about who may write
that is not in it reads a rebuilt file as read-only, and every reader
of the walk's ownership reads it as owned. An entity of the post-image
is a **dependency entity** if

- one of its declarations lies in a read-only file. A declaration lies
  in the file of its **expansion location**: the file it is written in,
  and for a declaration that a macro expansion produces, wholly or in
  part, the file that holds the outermost invocation. It also lies in a
  read-only file if its **name token** (the token that spells its name;
  an implicit declaration and one with no name have none) is spelled in
  a read-only file: a dependency macro's body that spells the name. A
  name token spelled in no file (made by `##`, in scratch space) is
  decided by the expansion location alone. So is a **using-declaration
  at namespace scope**, whoever spells its name (WP-783; the shadows it
  introduces are implicit): it declares no entity and has no linkage, so no
  binary holds that name, and the namespace it is written in is the
  only one that has it. Linkage specifications and `export` are no
  scopes here. Every other declaration keeps the rule, one that also
  declares no entity (a namespace alias, a using-enum-declaration, a
  using-declaration of a class) included. A declaration with
  no location in a file (a builtin, an implicitly declared function)
  lies in a read-only file; so does one whose expansion location is in
  a buffer that is not a file (`<built-in>`, the command line, a
  buffer whose name begins with `<`, scratch space), in a file the
  image cannot map to a subject path (§5.1), or in a file read after
  the walk was given its files. This holds under every ownership, a
  walk with every file owned included: such a declaration is never
  owned (`tests/rules/owned/builtin-declarations-read-only`). An entity
  with more declarations than
  the walk follows (`digest.md` §2, the redeclaration limit) is a
  dependency entity: an unread declaration might be in a read-only
  file;
- where a file is read-only, it is so **per inclusion**: a file,
  owned or rebuilt, entered through an include chain that passes
  through a read-only file (a file that includes it, or one further
  up, is read-only by its own path) is read-only for that inclusion in
  that translation unit, whatever the run's files say of it. An
  entered inclusion whose body was read affects only that inclusion: an
  unguarded owned file included in a dependency namespace by a
  read-only header and separately in an owned namespace by an owned
  file stays read-only in the first inclusion and owned in the second
  (`tests/rules/owned/skipped-xmacro-per-inclusion`). A **skipped**
  inclusion counts as an inclusion for this purpose (WP-180, from
  Kiln's preprocessing record inclusions table): in a translation unit,
  a non-read-only file `F` is **tainted** read-only if (a) a file that
  is read-only by its own path or entered through a read-only include
  chain holds an inclusion directive (`#include`, `#include_next`,
  `#import`, or header-unit `import`) resolving to `F` that was skipped
  (`SkippedOnce`, `SkippedGuard`, `Imported`, `AfterDepthLimit`), was a
  header-unit `import` (even when its row's outcome is `Entered`, since
  a header unit's locations do not chain back to the import site; WP-180
  fix round 2 MF2), or was an `Entered` inclusion of `F` whose body was
  not read — defined as an entered instance of a file entered more than
  once whose skipped conditional group (or an earlier branch of the same
  conditional) read a macro defined in an earlier entered instance of
  the same file (`skipped_by_own_macro`, as in a non-MI-optimized
  include guard such as `#if !defined(G) && !defined(H)`) — or (b)
  **transitively**, a tainted file `X` holds an inclusion directive
  (entered or skipped) resolving to `F`. (Every other `Entered`
  inclusion that is not a header-unit `import` has its body read and
  affects only that inclusion, so `.def`/X-macro headers with default
  `#ifndef DECL` guards stay per-inclusion; `skipped-xmacro-default-def-init`,
  `skipped-xmacro-default-def-enum`.) Every declaration in a tainted
  file `F` (and any name token spelled in `F`) is read as lying in a
  read-only file in that translation unit, exactly as if the read-only
  inclusion had been the one entered; `Fixed.through` and WP-118's
  `cutters` hints name the first read-only file that cut the chain. A
  skipped inclusion in an owned chain changes nothing. A rebuilt file
  on a clear chain passes nothing on (`rebuilt → owned` entered or
  skipped stays owned, and `rebuilt.relied` lists that rebuilt entry
  whenever a mapped entity or namespace reference relies on the skipped
  row not seeding a taint), while `rebuilt → read-only → owned` and
  `read-only → rebuilt` (entered or skipped) are read-only and
  propagate transitively. If the inclusion record is absent or
  incomplete (`TRUNCATED` or `LOC_SPACE_EXHAUSTED`) under per-file
  ownership, or if any seeded read-only inclusion or any inclusion in
  the transitive closure resolves to no file or to a file that was
  never entered in that translation unit, the walk fails closed: every
  file answers read-only (never owned by default) and the `<order>`
  unit is marked indeterminate (`owned/unmatched-skipped-inclusion`,
  `owned/incomplete-inclusions`, `owned/no-inclusions`). *Interim
  fail-closed rules for skipped conditional groups* (WP-180 fix rounds 1
  and 2, §9.2): without scanning source bytes, the walk checks
  `PpRecord::conds()` (`NotTaken` and `NotEvaluated`, including
  `IncContext::Imported` conditionals) in two cases: (1) if any tainted
  file's instance (excluding only `skipped_by_own_macro` instances) or
  an imported unit on a read-only chain has any skipped conditional
  group, `<order>` is marked indeterminate with cause
  `ownership/skipped-group-in-tainted-file` (naming `file:line` of the
  group's opener; `tests/rules/owned/skipped-group-in-tainted-file`);
  (2) in every instance whose site is on a read-only chain and in every
  instance of a read-only file (the main file included), if a skipped
  conditional group has a condition — or an earlier branch of the same
  conditional — that read an **owned or influenced** macro, `<order>` is
  marked indeterminate with cause
  `ownership/skipped-group-reads-owned-macro`
  (naming `file:line` of the group's opener;
  `tests/rules/owned/skipped-external-guard-ro`,
  `skipped-dispatch-no-decls`, `skipped-foreign-guard-tail-decl`,
  `skipped-r*`, `skipped-s*`, `skipped-v*`). *The dependency's build*
  is any variant of the translation unit (design 180r2 §1): a
  preprocessing of the same read-only text in which (V1) no directive
  of a non-read-only file takes effect (no `#define`, `#undef`, stack
  event, `#line` or `__COUNTER__` use), over the same set of files (the
  file set is not varied: an owned file present here is present there,
  so `__has_include` of a literal owned path is clean, `r4a`, `r4d`,
  accepted, `known_limit_wp247_r1_has_include_of_a_literal_owned_path`;
  one named by an owned macro is a read of it, `r4b`, refused); (V2)
  every read-only instance that this build enters through read-only
  text outside every owned or influenced group, under an inclusion
  directive that is not computed (g), or under a closed world is judged
  as a written one (g), is taken as entered there too
  (limit (iv): an assumption, not a fact of every variant; an owned
  `#undef` of a read-only guard re-enters here a file a variant skips,
  `r2a`, accepted; an instance entered under an owned or influenced
  group, or through a computed inclusion, may be absent there, which
  (b), (g) and (h) answer for); (V3) wherever read-only text
  mentions a name (in text, a directive operand or a pragma operand)
  whose binding here differs from its binding under (V1), that name may
  be bound to anything; (V4), for the count only, each `-D` or `-U` of
  this command line may be absent or different. A decision in read-only
  text is *clean* when it is the same in every variant. *F1*: a stack
  event only a variant runs matters only for a name that has a
  `push_macro` or `pop_macro` in this translation unit, and for
  `__COUNTER__`. What a condition read is decided by one walk of the
  translation unit in preprocessing order (WP-180 fix round 3, designs
  180r and 180r3: its conditionals, and the `#define`s, `#undef`s and
  entered inclusions of every name a condition reads, with one
  conditional stack; `push_macro` and `pop_macro` only name the evented
  names of (d)): (a) a definition is *owned* when it is made in a non-read-only
  file (excluding only a tainted file's own file under a
  `reads_earlier_self` guard skip); (b) every directive has a *class*:
  **owned** when its file is not read-only; **influenced** when not
  owned and made while an open taken group whose conditional lies in a
  read-only context (a read-only file, an instance on a read-only
  chain, a tainted file) read an owned or influenced definition or
  tested an undefined name that is a hit (c); **clean**
  otherwise. A definition made by an owned or influenced `#define` is
  owned; everything inside an inclusion entered under such a group is
  influenced, and influence is transitive (`skipped-r07*`,
  `skipped-v01`–`v07`, `skipped-v12*`); (c) per name, a flag
  `cleared_by_owned` is set when an owned or influenced `#undef` ends a
  read-only, command-line or predefined definition (or a chain of
  redefinitions holding one), and is cleared only by a clean `#define`
  of the name; a read-only `#undef`
  does not clear it, and a test of an undefined name is a hit exactly
  when it is set (`skipped-s01*`, `skipped-s02*`, `skipped-v09*`,
  `skipped-v10*`, `wp180r3_clean_define_resets_cleared`); (d) **the walk holds no model of the macro stack.**
  A name is *evented* when the translation unit has any `push_macro` or
  `pop_macro` of it, in any file, by `#pragma` or `_Pragma`, matched or
  not. Every read of an evented name by a condition (tested, expanded or
  left) is a hit, and is not exempt for the condition's own file
  (`wp180r3_evented_name_read_refused`,
  `…_tested_left_or_chained_refused`,
  `…_influences_its_taken_group`, `…_not_exempt_for_own_file`); (e) an owned
  conditional is absent from the dependency's build, so directives under
  an owned taken group are not influenced, as an unconditional owned
  `#include` of a read-only header is not (`skipped-v08`, `skipped-v13`;
  limit (iv)); (f) a condition's read of the builtin `__COUNTER__`,
  `__LINE__`, `__FILE__`, `__FILE_NAME__`, `__BASE_FILE__` or
  `__INCLUDE_LEVEL__` (Kiln's builtin definition, never a spelling) is a
  hit: `#line` sets the first four (`__BASE_FILE__` by a `#line` in the
  main file), the inclusion depth the last
  (`wp180r3_state_builtin_reads_refused`,
  `wp180r3_line_file_state_reads_refused`, P1c fix round WA-2).
  `__TIMESTAMP__`, `__DATE__` and `__TIME__` are not hits: no directive
  sets them, the build's clock and files' times do; (g)
  **computed inclusions.** If an inclusion directive in a read-only
  context has a macro-expanded operand (its row has a read) or is
  malformed, `<order>` is indeterminate with this rule's cause naming
  the directive: the dependency's build may enter another file
  (`wp180r3_computed_include_in_ro_context_refused`). The operand is
  not judged, unless the run declares its closed world. Then a directive
  that names a file, is not influenced and lies in an ordered stream is
  judged as the inclusion of the same header written out, when the record
  says what its operand read and each definition read is clean: made by a
  directive that is neither owned nor influenced, of a name that is not
  disturbed (h), and not a builtin
  (`wp901_clean_computed_include_is_judged_as_written`,
  `wp901_computed_include_with_an_unclean_operand_refused`;
  `spec/landed/verify/WP-901.md`; what this accepts wrongly is limit
  (vii)). (h) **guard skips.** A name is *disturbed* when it is
  evented or an owned or influenced directive ever defined or undefined
  it. If an inclusion of a read-only file, in any context, is
  skipped by its guard and the guard macro is disturbed, `<order>` is
  indeterminate likewise
  (`wp180r3_guard_skip_of_disturbed_guard_refused`). So too (P1c fix
  round, WA-1; WP-247) when such an inclusion is not entered because of
  `#pragma once` or an earlier `#import` of the file (`SkippedOnce`)
  and the file is *marked*: an inclusion that entered it did so under
  an influenced group (b), which the dependency's build may not enter
  (`wp180r3_once_or_import_skip_after_influenced_entry_refused`), or a
  `#pragma once` of it took effect under an influenced group (Kiln's
  `PpRecord::onces()`), which the dependency's build may not run: a
  presence bit per file, with no order. A skip is judged whatever the
  context of the skipping directive, owned code and forced includes
  included: the file's state, which read-only text set, decides it
  (WP-247, ledger row 89; `wp247_row89_once_skip_owned_ctx_or_influenced_pragma_refused`,
  `wp247_once_and_guard_skip_variants_refused`, clang 0 / 1 each;
  controls and the named over-refusals `vb2`, `va4`, clang 0 / 0:
  `wp247_once_and_guard_skip_controls`). Accepted still: a
  `_Pragma("once")` that Kiln records at the expansion location of its
  outermost invocation, so that a once written in a macro argument under
  an influenced conditional is placed before it, and one an owned macro
  expands to in read-only text is not under influence (row 89, narrowed;
  `known_limit_wp247_once_record_at_expansion_location`, clang 0 / 1
  each); a `#pragma once` in a skipped group (limit (ii)); and a
  `#pragma once` under a taken group a command-line macro governs
  (limit (iii); `known_limit_wp247_skipped_or_cmdline_pragma_once`).
  When the walk cannot place its directives in order
  (below), every guard is disturbed and every such once or import skip
  is a hit (`wp180r3_mutant_killers_r2_r3_r4`); a `#pragma once` in no
  known context makes the walk unable to (WP-247). These are decided
  without positions. A taken group
  that reads an owned macro and makes no directive influences nothing (`skipped-v08`). When the walk cannot place
  a directive in order (an instance it cannot reach; a `push_macro`,
  `pop_macro` or `#undef` in no known context; a `#define`, `#undef`,
  `push_macro` or `pop_macro` at a macro location whose outermost
  invocation holds a conditional directive, as a
  `_Pragma("push_macro(..)")` under an `#ifdef` in a macro argument,
  which the order puts at the invocation, before that `#ifdef`:
  `skipped-w01*`, WP-180 fix round 4), every skipped group of the case
  is a hit. Both causes depend on the table: a translation
  unit none of whose keys a rule matches has the digests of the walk
  under the empty table (`spec/digest.md` §3.4), so the walk holds the
  causes pending and applies them to `<order>` only where some rule
  matched a key of the translation unit, an unmapped dependency key
  included (`spec/landed/verify/WP-180.md` §9, "Deferral";
  `skipped-v17`, `ownership_observers.rs::wp180_fr3_shared_header_refuses_only_the_matching_tu`).
  A first match after the walk decided (a route that keys after it)
  stops the walk (`walk/late-first-match`), in every build. The
  deferral is of a class to keep in view, **a per-translation-unit
  deferral whose premise is made false by the very content it guards**
  (WP-180 fix round 4, MF-D1): the skipped group can hide the only part
  of the translation unit a rule would match (a read-only header that
  skips its `#include` of an owned header because of an owned feature
  macro, which the dependency's own build includes and compiles
  against). So the causes it drops are not lost: the verify job carries
  them, with the opener, outside the digests, in the post shard's
  section 44 `ownership_pending` (`spec/model.md` §8), and a run any of
  whose observers' shards carries one is not verified, the report
  locating each opener (§9.3, §9.4; `ownership_observers.rs::wp180_fr4_*`).
  The digests are unchanged (the empty table's, `tests/inert`); only
  the run's verdict reads the section.
  At Kiln pin `fba458ceb`, Kiln WP-3728 (`PpRecord::skipped_inclusions()`)
  narrows both checks: for a read-only file (`is_ro_file`), rule (2)
  (`ownership/skipped-group-reads-owned-macro`) refuses only skipped
  groups that contain a skipped inclusion directive (`#include`,
  `#include_next`, `#import`, `#embed`), removing the `skipped-t01` and
  `skipped-t02` over-refusals (a non-read-only file on a read-only chain
  can hide its own declarations directly without an `#include`, so all its
  skipped groups remain checked); and for rule (1)
  (`ownership/skipped-group-in-tainted-file`), a skipped group inside a
  tainted file refuses only when it holds a skipped inclusion directive,
  removing the classic non-MI `#ifndef ... #else ... #endif` (`q14`)
  over-refusal. Slip requires `-fkiln-pp-record=full` (`PpRecordScope::Full`,
  Kiln WP-3729 / #976) whenever preprocessing recording is enabled, and
  `Inclusions::from_record` fails closed (`incomplete`) on a narrower
  `Structure`-scope record or an unplaced skipped inclusion. *Limits*:
  (i) where a skipped file's declarations cannot be known in the
  translation unit that skipped it (for example, a guard macro defined
  before any entry so the file body was never parsed), the walk does
  not parse the file a second time; only the declarations present in
  the translation unit's AST are read; (ii) **residual WP-3728 limits**:
  a two-step read-only pattern where a skipped group holds a `#define`,
  `#undef`, `push_macro`, `pop_macro` or `#line` (with no `#include`;
  `i10`) that controls a later skipped `#include` in a read-only
  file, or a `#pragma once` that the dependency's build runs and that
  makes it skip a later inclusion this build enters (`vg_skipped_pragma`,
  clang 1 / 0; `known_limit_wp247_skipped_or_cmdline_pragma_once`), and a C++20 `import "own.h";` inside a skipped conditional group
  (not a `#` directive, so WP-3728 does not record it), are not caught by
  `has_skipped_inc`; (iii) **command-line macros and predefines (option
  (c): counted and noted; indeterminate where the group holds a skipped
  inclusion and read a command-line macro; counted where it read only a
  predefine)**: a command-line definition (`-D`), command-line undefine
  (`-U`), or compiler predefine (`<built-in>`) is not owned, and the
  dependency's own build may use different flags (`-DDEP_BUILD`,
  `-DOWN_H`, `-DDEP_NO_OWN`, `-DDEP_NO_F`, `-U`), so a skipped
  conditional group in a read-only file or on a read-only chain whose
  condition (or an earlier branch) reads one may be taken there and
  bring in owned code. What a skipped inclusion directive there would name
  decides, not what skipped the group: a group that holds one (an `#embed`
  too) of an owned or rebuilt file, or of a macro, makes `<order>` **indeterminate**, unless
  the run declares its closed world (`spec/landed/verify/WP-242.md`). A
  skipped inclusion Kiln could not place in a group makes the record
  incomplete (`owned/incomplete-inclusions`, above). Any other such
  group is **not refused**; the answer is wrong where the dependency's
  own build uses different flags and the group hides declarations itself
  (`wp180_fr3_command_line_macros_are_a_named_limit`,
  `wp180_limit_iii_x1c_d_counts_and_notes_without_refusal`,
  `wp180_limit_iii_wa_e1_rename_cmdline_define_counts_and_notes`). WA-1
  of WP-216's review, a `-D` that reaches an inclusion's condition
  through a `#define` made in a group it governs (`#ifdef CMD_A` /
  `#define DEP_NO_OWN 1` / `#endif` / `#ifndef DEP_NO_OWN` / `#include
  "../own/own.h"` / `#endif` under `-DCMD_A`, and `USE_OWN` defined 0
  and 1 in the two branches), is a derived read below (`SF-F1`). It is
  indeterminate by what it includes
  (`wp216_r3_wa1_derived_definition_is_indeterminate`).
  To make this exposure visible and measurable on LLVM before narrowing,
  every such skipped group that read a command-line `-D` definition, a
  command-line `-U` undefine that ended a definition
  (`DefSource::CommandLine` with `ended.is_some()`, excluding compiler
  predefines, plain `-U` of an undefined name (`f11`), and groups already
  refused by rule (2)), or a **derived** macro whose `#define` or
  `#undef` ran inside an open taken group in a
  read-only context whose `acc_cmdline` is non-empty (propagating through
  entered inclusions just as `infl` propagates influence, recording the
  inherited root command-line macro names; `SF-F1`, `f01`, `f01b`) is
  counted in `verify.ownership.cmdline_skipped_groups` (§7.2, emitted
  when non-zero on each `ok` verify shard under non-empty rules and
  summed in the report) and recorded in section 47 (`cmdline_skipped`,
  `spec/model.md` §8) for deterministic per-site notes and a top-20
  per-root-macro breakdown (§9.4, `spec/edits.md` §10.5; `N-g1`); the
  count itself does not change the verdict (the inclusion rule above
  does, whatever decided the group); a later package will narrow it with
  a token-level content check of the skipped group
  ([KR15](../docs/requests/KR15-skipped-inclusions.md)). Compiler
  predefines and command-line flags other than `-D` (and
  definition-ending `-U`) are excluded from the count by definition.
  *The count's contract* (design 180r §4; `N-F1`, `WA-g2`, `MF-g1`,
  `SF-h1`; design 180r2): the count is informational and per observer;
  it is a lower bound, and the classes below are the known ways it is
  off; a zero count never proves independence from flags, and a group refused by rule (2) is never counted.
  **Over-counts** (the count may exceed the truth): (U1) short-circuited
  operands (`#if 0 && CMD_X`, `f10`), because macro expansion precedes
  evaluation; (U2), (U3) left the count with design 180r3 (a group
  whose condition reads an evented name is refused by rule (2) (d), not
  counted: `h07`); (U4) a `__COUNTER__` or `__LINE__`
  read whose value is the same either way; (U5) the per-macro breakdown
  credits each macro of a site's union with the site's whole count, so
  the per-macro figures can sum to more than the total (`h14`, `N-h1`,
  `ownership.rs::wp180_by_macro_credits_site_union`). **Under-counts**
  (the count may fall short): (L1) absence: a `#define`, `#undef`,
  `push_macro`, `pop_macro` or `#include` inside a group this observer
  **skipped** that depended on a `-D` macro (`#ifdef A` / `#define X 1`
  / `#endif` without `-DA`; `h04`, `g03n`, `g03a`), because Kiln records
  no macro directives in skipped groups (WP-3728 records only the
  inclusion family), until a token-level content check of skipped groups;
  (L2) a computed inclusion whose header name comes from a `-D` macro,
  which a closed world accepts and the open one refuses (g)
  (`#include CFG`, and `#include_next`/`#import` alike; `g10`,
  `WA-g2`), because the stream records no reads for inclusion operands
  at this pin (Kiln WP-3828 records them; `#if !__has_include(CFG)` is a
  conditional read and is counted); (L3) `#line` (`#line 100` under
  `#ifdef A`, `#line LN`; `h09`, `h09b`), until Kiln WP-3893, also a rule (2) limit, (f); (L4)
  macros the dependency's build defines and this observer's command line
  does not mention at all; (L5) predefines and flags other than `-D` and
  definition-ending `-U`, by definition; (L6) a `-D` macro whose
  replacement in the dependency's build would run a stack event or
  `__COUNTER__`, or name another macro in a pragma operand (`k1`–`k4`);
  (L7) a group rule (2) does not judge (no inclusion in it) whose
  condition reads an evented name or a state builtin: it is neither
  refused nor counted, its provenance having come only through the
  stack model design 180r3 removed (case 8 of
  `wp180_limit_iii_cmdline_skipped_variants`, the two-names cases of
  `wp180_limit_iii_fr1_wa_g1_wa_g2_and_sf_g1`); accepted, as ruled at
  the P1c review: the count is an estimate whose under-counts are named,
  and the verdict does not move (review P1c `l7_define`, `l7_guard`,
  `l7_hasinc`, `l7_nested`: limit (ii), accepted before and after;
  `wp180r3_l7_unjudged_evented_groups_limit_ii`). A group whose condition
  reads an evented name is refused by (d), not counted, when judged
  (`h01`–`h03b`, `g06a`, `g06c`, `h05`–`h05f`, `r07`, `k1`, `k3`, `k4`;
  `wp180r_limit_iii_stack_provenance_by_matched_push`,
  `wp180_limit_iii_pragma_operator_shift_from_cmdline_macro`,
  `wp180r3_interim_over_refusals`); the named bounds are pinned by
  `wp180_limit_iii_named_bounds_line_counter_balanced_shift`. *Nesting
  rule* (`N-F3`): a conditional directive nested inside a skipped group
  (`CondOutcome::Dead`) is not evaluated and not counted separately (the
  enclosing skipped group covers it once); a conditional nested inside a
  taken group is judged on its own (and its earlier sibling branches')
  reads — including any command-line provenance inherited by directives
  inside the enclosing taken group — and not merely by syntactic nesting;
  each skipped sibling branch (`NotTaken` or `NotEvaluated`) of a
  conditional whose condition or an earlier branch read a command-line or
  derived macro is counted as one skipped group. An owned `#undef` or
  `#define` that changes a command-line macro's binding is already
  refused by rule (2) (c), and an owned `push_macro`/`#undef`/`pop_macro`
  (or `push_macro`/`#define`/`pop_macro`) pair that restores a `-D` macro
  makes the name evented, so a judged read of it is refused by (d)
  (`N-F2`). **Command-line once and guard skips** (WP-247 fix round 1):
  a guard or once skip (`SkippedGuard`, `SkippedOnce`, any context) of a
  read-only file whose inclusion row's Kiln provenance
  (`Inclusion::provenance`) has `CMDLINE` is counted in
  `verify.ownership.cmdline_once_guard_skips` (§7.2), not refused and
  not indeterminate (a CMake precompiled header is a forced include, so
  indeterminate would refuse every unit that has one): a skip inherits
  the provenance of the guard definition or the `#pragma once`/`#import`
  that marked the file (Kiln WP-3963/3971), so a `#pragma once` under a
  taken group a command-line macro governs (`#if defined(CMD_ONCE)`
  built `-DCMD_ONCE`, `vc3`), a guard defined only under `#ifdef CMD_G`
  (`vc5`), a `-D` with a value, a `-U` (of a `-D` or of a predefine), an
  `#elif` chain, a macro read-only code derives from a `-D`, and a
  forced include (`-include`) that enters the file first or defines what
  its once reads are each counted once per skip (clang 0 / 1 each;
  `wp247_r1_cmdline_once_guard_skips_counted`). The count reads the
  inclusion rows' provenance, not only `cond_provenance`; WP-242
  (configuration provenance) reads inclusion-row provenance too. Not
  counted: a skip of an owned file, a skip whose guard or once no
  command-line input decided (an unrelated `-D`), the row rule (2)
  refused with, and a skip a predefine alone decided (`PREDEFINE`
  provenance, `#if defined(__OPTIMIZE__)` built `-O2`, clang 0 / 1:
  neither counted nor refused,
  `known_limit_wp247_r1_predefine_decided_once_not_counted`). Over-counts:
  a skip whose flag the dependency's build passes too (Slip sees one
  build), the skip of a forced include's own line after an earlier
  entry, and a guard skip whose definition a forced `#undef` made
  `CMDLINE` though nothing differs (a forced `pch.h` enters `g.h` and
  `#undef`s `G_H`, `dep.h` includes `g.h` twice: `f7`, clang 1 / 1,
  counted 1). Skips made from owned code are counted as any (`k1`, `k2`).
  A guard macro defined on the command line is counted as skipped
  groups: the file is never entered, so no skip row exists, and its
  skipped `#ifndef` groups are (`vc1`,
  `wp247_once_and_guard_skip_controls`); (iv) **a
  read-only definition is taken as present in the dependency's build
  wherever it is made**: a read-only header that owned code includes,
  conditionally or not, is taken as the dependency's build includes it
  (e); the same direction covers an owned `#undef` of a read-only guard
  (`r2a`; under an owned `#if`, `r2d`; before an owned inclusion, `r2c`),
  a read-only forced include that `#undef`s a read-only guard (`-include
  dep/pch.h`, which enters `g.h` and then `#undef G_H`, before `dep.h`
  includes `g.h`: `f1`) and a taken read-only group reading an owned
  macro (`r2f`): clang 1 / 0 each, more read-only text here than there,
  accepted
  (`known_limit_wp247_r1_owned_undef_of_read_only_guard`); (v) **header units**: a header unit's locations do not chain back
  to its import site, so an owned header that a read-only header unit
  includes is not tainted by it; every translation unit that imports a
  header unit is indeterminate (`<order>`, `UnitInfo/imports`), which
  keeps it safe (`wp180_fr3_header_unit_known_wrong_behind_imports_h2`
  pins the present, known-wrong list behind that cause), and a
  header-unit import without a built module file (its row is
  `Entered`, `is_header_import`) produces no `IncContext::Imported`
  conditional, so that path of the checks is
  tested only synthetically; (vi) **events only the dependency's build
  runs**, under F1: closed by (d), (f), (g), (h) at the price of these
  over-refusals, until the rule moves onto Kiln's shadow preprocess
  (design 180r2, P3): every judged read of an evented name (`r03`, `o2`,
  `h01`–`h03b`, `g06a`, `g06c`, `h07`, `i15`, `k1`–`k4`); every judged
  read of `__COUNTER__`, `__LINE__`, `__FILE__`, `__FILE_NAME__`,
  `__BASE_FILE__`, `__INCLUDE_LEVEL__` (`c3`, `h08`, `i05`, `i17`); every
  translation unit that reaches a computed inclusion in read-only text,
  whatever its outcome (`k_r3_once`, `k_r3_guard`), under a closed world
  only one whose operand is not clean (g); every guard skip of a
  disturbed guard, and every once or import skip of a file an influenced
  inclusion entered (`wp180r3_interim_over_refusals`); a state builtin
  read in an owned header's own guard, not exempt for its own file
  (`k_r2`, clang 0 / 0); every guard and once skip of a stream the walk
  cannot order (`k_r4`). **Known wrong answers that
  remain** (`wp180r3_f1_residuals_accepted`): a push and its pop both
  hidden in owned macros (`j1`); a `push_macro`/`pop_macro` pair whose
  operand an owned macro chose, naming a macro with no other stack
  event (`J1B`); an owned macro that the dependency's build binds to
  `_Pragma("once")` in a file included twice (`D`), and the other way
  round, an owned macro that is `_Pragma("once")` here and empty there
  (`vh`); a `_Pragma("once")` in a macro argument under an owned group
  (`vj`). `vh` and `vj` are Kiln's record: `PpRecord::onces()` gives the
  expansion location (ledger row 89;
  `known_limit_wp247_once_record_at_expansion_location`). A `#pragma
  once` in a skipped group (`vg`) is limit (ii); command-line once and
  guard skips (`vc3`, `vc5`) are counted under limit (iii). Clang 19
  proofs: `refs/archive/design-180r3`; (vii) **a computed inclusion that
  names another file in a build the database does not show**: under a
  closed world (g) accepts it, the change is published, and that build can
  have another value afterwards. The open world refuses the first three.
  An identifier that the operand leaves unexpanded has no read, so an owned
  `#undef` of it is not seen
  (`wp901_known_limit_closed_world_identifier_left_in_the_operand`); the
  other definition of the operand is in a group skipped here, which records
  none (limit (ii);
  `wp901_known_limit_closed_world_operand_defined_in_a_skipped_group`); the
  operand is a command-line macro
  (`wp901_known_limit_closed_world_operand_of_the_command_line`); and the
  same choice between two inclusions that are written out, which both worlds
  accept
  (`wp901_known_limit_closed_world_written_choice_in_a_skipped_group`). The
  dependency was compiled against what it
  includes, so its binary bakes in the types, typedefs, exception types
  and RTTI of an owned header it includes: moving them breaks it
  (`tests/rules/owned/dependency-built-against-owned-*`,
  `tests/rules/owned/skipped-*`). Kiln has one buffer per file and one
  location range per inclusion, so each inclusion is decided on its own
  (subject to the skipped-inclusion taint closure above); an includer
  that is no file (the command line) does not make a file read-only. An
  owned file that includes a read-only one stays owned;
- or it is a specialisation of a template, implicit, explicit or
  partial, or a deduction guide made from a template's constructors, and
  the template is a dependency entity. A specialisation is keyed by its
  template and its arguments, and the one a source writes has the key of
  the one an instantiation makes (§4 step 4 depends on it);
- or it is an implicitly declared member and its class is one.

Every other entity is **owned**. Ownership is decided once per entity,
from all its declarations in the translation unit: not by its first
declaration, nor by its definition (an owned definition of a function a
dependency header declares is the dependency's). The walk maps a key bottom-up as above,
with two changes:

1. **A rule matches an entity only if the entity is owned and not
   existing** (`mapped(e) := owned(e) && !existing(e)`; for a namespace,
   its own view below).
2. **The namespaces that enclose a member of a namespace are mapped from
   the member's point of view.** For a mapped member (owned and not
   existing), the rules of kind `namespace` apply along the chain of
   namespaces that enclose it, whoever else opens them. For a dependency
   member or an existing member, no rule applies to any namespace of that
   chain. A parent that is not a namespace (a class, a function, a
   specialisation) has one key, its own, and its members have it as their
   parent. A namespace's own unit is a member of the namespace that
   encloses it like any other entity: its own view is mapped iff it is
   owned (none of its openings lies in a read-only file) and does not
   stay ("Entities that were already there" below).

What a discriminator mentions (template arguments, parameter types) is
mapped as that entity is, by its own ownership: with a dependency
template `vec` and an owned `Mine`, `legacy::vec<acme::Mine>` is written
`legacy::vec<legacy::Mine>`, and its member `size` under that key.

So `acme` mapped to `legacy` says where the **owned** members of `acme`
came from, and nothing about the rest:

- A dependency's declaration that the edit moved into `acme` (a
  dependency header included inside a moved block; a dependency macro
  that opens the namespace, redefined by owned code) keeps `(acme, …)`;
  the pre-image's `(legacy, …)` has no counterpart; both are findings.
  Without this rule the two images are isomorphic and the edit verifies,
  although the dependency's binary still defines the entity in `legacy`
  (pitfall row N34).
- A dependency that itself opens `acme`, before and after, has the same
  keys in both images, and the owned members of `acme` are still mapped:
  their keys agree. The namespace's own unit is the dependency's (one
  opening is read-only), keyed `acme`; and since owned entities are keyed
  under it, it also has a unit **in the owned view**, keyed `legacy` under the rule,
  with the namespace's one digest (`digest.md` §3.4 "A namespace's unit
  in each view", WP-140). That unit is the pre-image's `legacy`'s
  partner, and the rule is used by it (`via`, §9.2). So a correct move
  into a namespace that a dependency opens verifies
  (`tests/rules/stale/dependency-opens-target-moved`, `tests/rules/views/`,
  pitfall row N46), in every observer alike: one that does not include
  the dependency has `acme` owned and mapped, the same unit
  (`views/target-opened-observer-without-dependency`, and two observers
  that reach the dependency's opening through different headers,
  `views/observer-direct`, `observer-through-header` and
  `crates/slip_cli/tests/verify_job.rs`
  `wp140_relocation_into_a_namespace_a_dependency_opens_over_two_observers`).
  The digest is the namespace's, over every opening, in both views: an
  owned opening that adds `[[deprecated]]`, or a dependency's `inline`
  that the pre-image's namespace did not have, is a difference
  (`views/deprecated-owned-opening`, `deprecated-dependency-opening`,
  `inline-reopened-plain`). An attribute that applies to the
  declarations of its own opening only (`visibility`,
  `type_visibility`) is not the namespace's: each such declaration's
  unit holds it, so a split that keeps it for each declaration is equal
  and one that changes it is a difference of those declarations
  (`spec/digest-kinds.md` §10.1, "A namespace"; WP-261;
  `views/visibility-owned-opening`, `visibility-readonly-opening`,
  `visibility-swapped-openings`). **A view of a namespace exists iff
  a member of that view exists in it**, where a member is (a) an
  entity whose semantic parent is the namespace, declared by the source
  or made by the compiler (an entity with C language linkage counts in
  every namespace one of its declarations is in, through linkage
  specifications, though it is keyed under `c_linkage`), (b) a written content-keyed declaration
  (using-directive, namespace alias, using-declaration, `static_assert`),
  or (c) a nested namespace, named, inline or unnamed, one of whose
  views of that view exists. A read-only opening or a namespace listed
  whole in `Declared.existing` holds in the dependency (unmapped) view
  even when empty (Addendum A4, WP-144); an empty owned opening is
  nothing; a declaration the compiler makes that is no entity (the
  using-directive an unnamed namespace implies) is nothing. It is decided from the
  declarations, never from what the walk keyed (WP-141 ruling, after
  WP-140 review F3). So an observer the edit did not touch that opens the dependency's
  `acme` only to specialise its template, or with an empty opening, is
  equal (`views/untouched-specialisation`, `untouched-empty-opening`,
  `verify_job.rs`
  `wp140_untouched_observers_that_open_the_dependency_namespace`; review
  F3), and an empty `legacy {}` moved there is a removal ("Open
  questions").
  A reference from owned code to a
  namespace that has an owned and a dependency part needs no
  declaration (`digest.md` §3.4 "A reference to a namespace", WP-141,
  WP-143).
  Where it finds members (a using-declaration's scope, the qualifier of
  an unresolved name or of a concept-id) it is written from the point of
  view of what it found, by the part that holds it. Where it names the
  whole namespace (a using-directive at namespace scope, a namespace
  alias at namespace scope) it is written with its own key's reading,
  and each other whole reading of an owned reference is carried as an
  **alternate** of its unit (only if every declaration that writes that
  unit offers it, WP-143 F6) and compared by step 1a (§4). An owned
  opening with nothing in it holds nothing and yet gives the namespace
  its owned view (WP-143 F3): it writes no view unit and enters no
  `E(k)`, so an observer that includes both dependencies and no owned
  member of `acme` verifies when the edit writes both guards
  (`namespace legacy {}` and `namespace acme {}`) before the split
  directives (`views/f3-both-guards-no-owned-acme`), and without the
  second guard reports `added <using_directive acme>` with an
  informational note (`Output::namespace_openings`) to add the owned
  opening (`views/f3-missing-second-guard`). A reference that names only
  some of the namespaces that share a key names less than the
  pre-image's did, and differs: a nomination the pre-image had and the
  post-image dropped is a finding whether or not a parsed lookup needs
  it. A kept directive may qualify for the outcome tier under §4 step 5 R1. The display name of such a
  using-directive says so, `<using_directive legacy (the part the rule
  leaves)>` or `(the part the rule moves)`, and `Output::namespace_parts`
  lists, per view key whose reading is not whole, the namespaces it
  misses and where each is first opened. *These words are provisional
  (the operator may reword them).* What stays failing closed: "Open
  questions", "References to a namespace that two views key".
- An owned declaration made through a dependency's macro
  (`LEGACY_DECLARE(Mine)` invoked in an owned file) is owned: its
  expansion location is owned, and its name `Mine` is spelled in the
  owned file, as an argument. The name token's spelling decides, not the
  spelling of the whole declaration, or every owned declaration behind a
  namespace macro of the dependency would be the dependency's. A
  dependency macro whose body spells the name (`#define LEGACY_API_DECLS
  void legacy_init(); int legacy_count();`) declares dependency
  entities wherever it is invoked: the dependency fixes those names, and
  its binary may define them (`dependency-macro-fixed-functions`,
  `dependency-macro-declares-fixed-name`). So does a name spelled in a
  dependency's body and passed on through an owned macro's argument
  (`dependency-macro-name-through-owned-macro`): the token is still the
  dependency's text.
- A using-declaration that a dependency macro writes in an owned
  namespace (`#define ENABLE_BITS() using ::lib::operator|;`, and
  `namespace legacy { ENABLE_BITS(); }` in an owned file) is owned
  (WP-783, `dependency-macro-using`, `-using-repeated`,
  `-using-nested`, `-using-in-linkage-block`): after the move it is a
  member of `acme` as it was one of `legacy`. This says where it
  belongs, not that the image is right: what the name stands for and
  each use of it are compared as before. If the body names something
  relative to where it stands (`using bits::q;`) and `acme::bits` is
  another namespace, the declaration differs
  (`dependency-macro-using-relative`), and if `acme` has an overload
  that a call then selects, the caller differs
  (`dependency-macro-using-other-overload`). With `#define ALIAS_L()
  namespace l = ::lib;` in the place of the macro the declaration stays
  the dependency's (`dependency-macro-namespace-alias`, and
  `dependency-macro-using-enum` for `using enum`). In a class or a
  block a using-declaration is part of the class or of the function,
  which decide as before (`dependency-macro-using-class-scope`,
  `dependency-macro-using-block-scope`).
- An owned explicit specialisation of a dependency template, an owned
  definition of a function the dependency declares, a function a
  dependency class befriends: dependency entities. They cannot move, and
  moving one is two entities, a collision or a pair of findings.

Ownership is read from the declarations the translation unit has. An
entity that the dependency declares only in a header this observer does
not include is owned here; an observer that includes both sees the
entity declared in two namespaces and reports it. Where one observer
reads the entity as owned (and moves it under a rule) while another
observer of the run reads it as a dependency's, the cross-observer
ownership fold (§9.6, WP-150) catches the disagreement and makes the run
`not_verified`.

Two holes remain where **no** observer of the run reads the
dependency's declaration as a dependency's, so neither a single observer
nor §9.6's fold sees it. Each is pinned in
`crates/slip_cli/tests/ownership_observers.rs` (S15, S16). Only the
second has a planned answer, the run-level check of WP-116 (an entity a
rule renames is defined in an owned file by some observer). That check
does not close the first: there owned code defines the entity (`Both`),
and where no observer shows the dependency's reading nothing does
(`spec/landed/verify/WP-146.md` §0.2, §3.6). The first has no planned
answer ("Open questions", "A dependency's header no observer includes").
A former third hole (S17 direct-first) — **a guard-skipped inclusion**,
where a file entered directly first was later `#include`d by a read-only
file and skipped by its include guard or `#pragma once` — is addressed
by WP-180 (`spec/landed/verify/WP-180.md`): per translation unit, and,
for a skipped-group cause the deferral drops in a translation unit no
rule matches a key of, at the run (section 44, §9.3), using
Kiln's preprocessing record inclusions table (`SkippedOnce`,
`SkippedGuard`, `Imported`, `AfterDepthLimit`, header-unit `import`,
own-macro non-MI guards, and the transitive closure above), together
with two interim fail-closed checks on skipped conditional groups
(`ownership/skipped-group-in-tainted-file` and
`ownership/skipped-group-reads-owned-macro`, §9.2); both former pending
cases (`dependency-built-against-owned-eh-direct-first`,
`dependency-built-against-owned-type-direct-first`) now produce findings
matching their `-through-dependency-first` pairs. The checks cover the
inclusions Kiln's record holds (entered, skipped, imported) and, for
skipped conditional groups, what each condition read in the observer's
translation unit; they do not cover what the observer's translation
unit cannot show. That is every named limit of §2.1 and §9.2: (i) a
skipped file's declarations that are absent from the translation
unit's AST; (ii) residual WP-3728 limits (two-step skipped `#define` →
later skipped `#include` in a read-only file, and C++20 `import` inside
a skipped group; `q14`, `skipped-t01`, and `skipped-t02` are now
determinate); (iii) a condition that reads a macro defined, or left
undefined, by any build's command line or predefines (`-DDEP_BUILD` of
the dependency's build, `-D` / `-U` of the observer's): a skipped group
that holds a skipped inclusion of an owned file or of a macro is
indeterminate, whatever skipped it (`spec/landed/verify/WP-242.md`); every `-D`/`-U`
hit, derived ones included, is counted in
`verify.ownership.cmdline_skipped_groups` and noted per site via
section 47, and is not refused by itself; a `-D`
that reaches an inclusion's condition through a definition made in a
group it governs is a derived hit (WA-1); and the count's under-counts
(§2.1 (iii), L1–L6), among them a predefine that acts through such a
definition, are not seen and are wrong where the builds differ; (iv) a read-only
definition taken as present in the dependency's build wherever it is made; (v) header
units, kept safe only by `UnitInfo/imports`; and the accepted
over-refusals `skipped-d04` and `skipped-d04c` (§9.2 (f)).

- **A dependency header no observer includes (S15).** The dependency
  declares the entity only in a header that **no** observer of the run
  includes (`observer-includes-owned-only`, equal; its pair
  `observer-includes-both`, a finding; S1–S4, S6–S10, S12, S17
  through-first, S18, S21–S23 where another observer does include it are
  closed by §9.6).
- **A pasted name.** A name made by `##` from tokens of a dependency's
  body (`#define DECL_INIT() void legacy_##init();`) is spelled in
  scratch space and decided by its expansion location: owned
  (`dependency-macro-name-pasted`, pending; its pair
  `dependency-macro-fixed-functions`). At this pin Kiln does not say
  which operands of `##` came from an argument, and a pasted name made
  from an owned argument (`TEST(Suite, Name)`) must stay renamable.

**The cost of the include-chain rule, and the class that answers
it.** The rule errs in the safe direction in one common shape: a file
the build generates that includes owned code. A CMake
precompiled-header file (`cmake_pch.hxx`, entered by `-include`), a
unity-build main file (`unity_0_cxx.cxx`) and a generator's fragment
(TableGen's `…GenRegisterInfo.inc`, which includes
`llvm/CodeGen/TargetRegisterInfo.h`) lie in the build tree, outside
every entry, and are read-only; every owned entity first entered
through one is a dependency entity for that observer, no rule renames
it, and a correct migration differs there (Demo 2: one observer in
4,059, where a header's first `#include` is a generated `.inc`). That
stays for a file the user said nothing about: knowing less never
accepts more. The user answers it by declaring the file **rebuilt**
(`--rebuilt`, `spec/edits.md` §2.1): the walk then reads it as an
owned file (`tests/rules/owned/generated-includer-of-owned`,
`generated-inc-includer-of-owned`, `main-file-read-only`: equal
declared, the difference undeclared). So an entity has one ownership,
and one key, whether an observer reaches it directly, through a unity
main file or through a precompiled-header file. Nothing is detected;
the report names the file when it sees the shape (§9.4, the hint).

`slip declare` (§2.3) refuses a `relocate` line whose entity is a
dependency entity and not a namespace (`DependencyEntity`).

With an empty rule table nothing is mapped and ownership is not
consulted: a digest of the map phase does not depend on `files`. A walk under
rules that is not given the run's files treats every file as read-only:
every key is then the key of the empty table (knowing less never
accepts more).

The run's files are in subject paths, and ownership is of **real
paths** (`spec/edits.md` §2.1). The job decides each buffer by the
subject path of the buffer's real path, its symbolic links resolved, and
never by the path as the front end spells it: a read-only file reached
through a symbolic link under an owned root is read-only, and so is one
reached through a link under a rebuilt directory; a file is rebuilt
only by its real path. That subject
path is a real path of the subject (or a created path under its real
directories) only because guard G6 (§5.3) holds: a post-image whose
links differ from the subject's along the routes the parse used is
`unverifiable`. `ReadOnlyFiles`
decides on the path it is given and normalises nothing
(`owned.rs`, `read_only_files_needs_the_real_path`).

Two kinds of key are not an entity's and are not decided by ownership:
the key of a `resolved` or `default_argument` unit has its entity's
mapped key as its parent, and a rule of either kind is refused (above);
the order unit's key is a constant. What the rules do to such a unit
follows from its entity's key.

**Why applying rules to the post-image is sound.** Let `φ` be the function
from the entities of `B` to keys that the walk computes. If no unit is
indeterminate, `φ` is injective except on merged namespaces. Equal unit
sets then say that `φ` is a bijection between the entities of `B` and those
of `A` (namespaces aside) under which every unit's content is the same,
every reference inside a unit included, because references are written as
mapped keys. That is an isomorphism of the two resolved programs, as far
as the units hold them (not the linkage and visibility an entity takes
from its namespaces, below; nor what §8 lists); the rules only choose
which isomorphism is tried. Within that, a wrong or missing rule cannot
make two different programs compare equal: it changes which keys the
post-image gets, and any key that then fails to line up is a reported
difference.

`φ` is over every entity the walk gives a key, not over units only: an
entity with no unit is still written into the references to it by its
mapped key, so if it shares that key with another entity, a reference to
one reads as a reference to the other. The collision of `digest.md` §3.4
is therefore counted over keys, whether or not a unit has them
(`crates/slip_digest/tests/rules/wrong/named-only-specialisations`,
`merged-local-extern`: before WP-103 both compared equal). A dependent
name in a template's definition is written as a name, which no rule maps:
the definition is compared by its names, and what such a name resolves to
is compared in the instantiations, derived units both images have (§4);
a template nothing instantiates is outside what is shown (§8;
`tests/rules/attempts/dependent-name-unused-template` compares equal
though the programs differ).

Two namespaces sharing a key is the one place `φ` is not injective. A
namespace's unit holds only what the namespace itself is (`digest.md` §5),
and its members are units of their own with keys that do collide if two
of them coincide. Generated code depends on which namespace an entity is
in through names, which is what a relocation declares, and **through two
properties the member takes from its enclosing namespaces**, which it
does not declare:

- **linkage**: a member of the unnamed namespace, or of a namespace
  within it, has internal linkage ([basic.link]/4); moved out, it has
  the linkage its declaration gives it (an inline function or a class's
  member functions become weak external symbols, a variable a global
  one), and moved in, internal;
- **visibility**: `__attribute__((visibility(…)))` on a namespace
  opening sets the default visibility of the symbols declared in that
  opening and in the namespaces written inside it.

**The rule: what an entity takes from its namespaces is in its own
unit.** Every entity whose semantic context is a namespace (and every
block-scope `extern` declaration, keyed in its namespace) has in its unit
the row `enclosing` (`digest-kinds.md` §1.7, WP-113): the linkage of its
name, whether an unnamed namespace encloses it, and the visibility its
enclosing openings give its declarations, all computed on the parse the
unit is written from. The visibility is found per declaration, from the
opening it is written in or, for one written qualified outside its
namespace, the latest opening of the namespace written before it; where
the declarations' visibilities differ, a use's symbol takes that of the
declaration most recent at the use, which no unit holds, and the unit is
indeterminate (`visibility_by_use`, `digest.md` §10). Which declarations
count is clang's: a specialisation of a class or variable template and
an instantiation take the template's, wherever they are written; an
explicit specialisation of a function template its own; a class or an
enumeration its definition (`digest-kinds.md` §1.7 item 5). A key holds names only (`digest.md` §3), and the
rules rewrite keys only, so the row is written as the post-image has it
and is not mapped: a relocation that changes either property for any
entity makes that entity's unit differ, whatever rule table is given. An
entity in a class or a function has no row: what it takes from the
namespaces it takes through that class or function, whose unit has the
row, and with it differs (a member function's symbol is internal because
its class is; a local class or a closure is the function's;
`spec/landed/digest/WP-113.md`, "The chain", also for friends,
specialisations and template arguments). A namespace has no row: it has
no symbol, and a merged namespace's unit is shared.

This closes the forms that WP-103 left open (`tests/rules/needs-wp113/`,
`tests/rules/enclosing/`): an entity of any kind relocated out of the
unnamed namespace, into it, or between namespace openings of different
visibility; a named namespace relocated, under its own name or another,
to or from a parent within the unnamed namespace; and a namespace
relocated between parents of different visibility. A relocation between
two named namespaces of the same visibility, or from an unnamed namespace
to another unnamed namespace, compares equal, as it should.

The argument is about one translation unit. The ownership rule above is
what makes the declared isomorphism one that the rest of the program
(code that was not edited and is not an observer) can be party to. It
fixes the key of every dependency entity whose parents are namespaces,
or dependency entities themselves, so the isomorphism is the identity on
those. It does not fix the key of a dependency member of an owned class
(a read-only file included inside the class body): the class has one
key, its own, and it is mapped, so the member's key is mapped with it
(`tests/rules/owned/dependency-members-in-owned-class`, equal). That is
harmless unless the dependency's binary defines the member under the
class's old name, which needs the dependency compiled against the owned
class: the include-chain rule above makes such a class read-only where
an observer sees the dependency include it (whether entered or skipped
by its guard, WP-180), and otherwise it is the two-observer hole.

**Entities that were already there** (WP-144). Owned code that already
lived in a rule's target namespace before the edit (`acme::x` beside a
moved `legacy::g`, under `relocate legacy => :: acme`) is declared in
`Declared.existing` and `Declared.existing_local` (§2). Whatever the
lists say, the keys remain a function of the post-image and the `DECL`,
the same function in every observer, so a wrong entry in either direction
moves a key away from the pre-image's (a finding):

- **Program-wide vs local.** An owned non-namespace entity whose key's
  parent is a namespace is **program-wide** iff WP-146's ownership lists
  take it (`own_lists.rs` `is_program_wide`, shared with `candidate` less
  its deduction-guide clause): not of a repeatable kind (`using`-declaration,
  using-shadow, namespace alias, using-directive, `static_assert`,
  friend), and not TU-local by the one predicate of `model.md` §3.1
  (`query::is_tu_local`: internal linkage by `Ast::linkage`, or no linkage of
  its own in or under an unnamed namespace; a linkage the walk cannot read is
  program-wide; typedefs and aliases outside unnamed namespaces are
  program-wide, as in WP-146 ruling 4). Every other owned non-namespace entity whose parent is a namespace is
  **local** (`static` helpers, unnamed-namespace members, namespace-scope
  `const`, `using`-declarations, etc.).
- **Two lists, one meaning each.** A program-wide entity is matched
  against `Declared.existing` by its probe key `U(e)`. A local entity is
  matched against `Declared.existing_local` by `(U(e), file(d))` for
  **every** declaration `d` of `e` (the subject path of `d`'s expansion
  location; a declaration in no file is not existing). A key entry never
  makes a local entity existing, and a file entry never makes a
  program-wide entity existing (the latter is soundness: a per-file
  answer for an entity with external linkage would verify a cross-observer
  collision). Any entity whose key's parent is not a namespace (a class
  member, a specialisation, a member of an instantiation, a local entity,
  a part, an entity with C language linkage) is not asked: it follows the
  key it is keyed under.
- **Made by instantiation** (WP-172). An owned entity every declaration
  of which was made by instantiation (`templ::made_by_instantiation`: a
  hidden friend Kiln declares in an implicit or explicit instantiation of
  a class template, `friend int hf(S) {...}` in `S<int>`) is keyed under
  its namespace, of which it is a member ([namespace.memdef]/3; the
  criterion is how it was declared, not whether lookup finds it there:
  a hidden friend of a non-template class, and a friend also declared in
  source, are matched by their own keys above). No declaration in source
  writes it, so no list names it (WP-172's owned lists leave it out, and
  an entry for one matches nothing and is reported unused, §9.2). Unless
  a namespace around it is listed (below), it is **existing iff, for
  every declaration of it, the class that declaration was instantiated
  in is existing**: starting from the declaration's lexical class and
  climbing semantic contexts (`ctx()`), out of each class specialisation
  to its template and out of each member class to its semantically
  enclosing class, the first class or class template keyed directly
  under a namespace (`Walk::instantiating_class`: `S` for `S<int>`;
  `Outer` for `Outer<int>::Inner` and `Outer<int>::Inner<long>`; `C` for
  `C::N<int>`). Its members are keyed under its key at any depth, so a
  rule reaches the class it was instantiated in only through that
  class, and the friend is in that class's namespace. A friend of a moved
  template is moved with it, one of an existing template stays with it,
  and one that a moved template declares too is moved. When no class
  specialisation lies on the climb, or a context that is no class is
  reached first, it is not existing (failing closed). An explicit
  specialisation's own friends are written in source: candidates, listed
  or not, never existing through the template
  (`rules/existing/hidden-friend-*`, `rules/existing/guard-*`).
- **The probe key `U(e)`** (`digest.md` §3.4 "Probe writing"). The key
  compared with the lists is formed without consulting `ns_table` or R1
  and R2: `e`'s key formed as a dependency entity's (namespace parents in
  the unmapped view, no rule applied to `e`'s own key, nor asked of it:
  for a member instantiated from a pattern, the pattern's name with no
  check of a rule on `e`, so the probe never asks whether `e` is existing
  while computing that answer, WP-172 S2), in probe writing,
  where any namespace named is written by its unmapped view key and any
  entity mentioned is written by its own key in probe writing. When
  either existing list is non-empty and the probe for a candidate entity
  `e` (or a namespace `listed(n)` query) aborts (a cycle, depth limit, or
  any cause) where `e`'s real key forms, `e`'s key receives that cause so
  its unit is indeterminate (failing closed: never `Verified`). When both
  existing lists are empty, no probe runs.
- **Whole namespaces.** Any named namespace `n` — **owned or not** — is
  **listed** (`listed(n)`) if `U(n)` is in `Declared.existing`, or if the
  namespace it is keyed under is listed. An unnamed namespace is listed
  only through an enclosing namespace. For a non-owned `n` (opened by
  both a dependency and owned code), listing `n` lists `n`'s owned part:
  every owned entity keyed under `n` (at any depth) is existing, `n`'s
  owned part stays (`stays = true`), and `n` gets no mapped view unit
  unless moved members exist; who may write still reads `owned`. Every
  owned entity keyed under a listed namespace (at any depth) is existing,
  and a listed namespace holds in the unmapped view even when empty, as a
  read-only opening does.
- **Pre-existing empty owned namespace openings (`Declared.existing_openings`,
  WP-223).** An empty owned namespace that already existed as a rule's
  target in file `F` (`namespace acme {}` under `relocate legacy => ::
  acme`) cannot be listed whole in `Declared.existing` (doing so would
  set `listed(acme)` and make moved members of `acme` existing, opening
  Attack B1a). Instead, `enumerate` records `(U(ns), F)` in
  `Declared.existing_openings` (DECL v6, `rules_id` v5) whenever a
  `Members` space (excluding `members`-overridden produced spaces) has an
  owned opening in `F`, holds no wide or local candidate in `F`'s
  `OwnedList`, and has no descendant space in `F` that already covers it.
  **Presence-only, per-observer pre-image semantics (WP-223 FR1 WA1):**
  an entry `(U(n), F)` in `Declared.existing_openings` applies to an
  observer **only if that observer's own pre-image has an owned opening
  of `n` in `F`** (read from section 43 `owned_lists` of that observer's
  pre shard, the map shard of round `pre` of §5.2 step 0: round 0 for
  `slip verify`, the run's own round in a transform's run; under
  matching `Ownership` and complete lists, and only from a space with
  `opened` set: a space listed for `F` only because a candidate keyed
  under it, or a nested namespace, lies in `F` is no opening; when
  absent, mismatched, or incomplete, no entry applies to that observer;
  a list blob that cannot be read or decoded fails the job, §5.2).
  These entries are the observer's **active subset**. It never matches
  post-image openings alone. When an entry `(U(n), F)`
  is active for an observer and the post-image has an owned opening
  (`in_owned_file`) of `n` in `F`, `ns_table` Pass 1 sets `stays = true`
  and `holds[0] = true` for `n` (as an empty read-only opening does,
  without affecting `owned`). It **never** sets `listed(n)` and
  **never** makes any non-namespace entity existing. If the probe `U(n)`
  aborts, its cause feeds `stays_cause` and `holds0_cause` (failing
  closed, WP-144 MF1). **`slip declare` writes `existing_openings` only
  from `enumerate`** (`slip declare` rejects hand-written
  `existing_opening` / `existing_openings` lines); **any value in a
  `DECL` v6 container is sound (inert or fail-closed)** because the
  verify job intersects `existing_openings` with each observer's own
  pre-image owned openings and entries are strictly presence-only.
  **Known over-rejection (WP-223 FR2):** the post-image must open `n` in
  `F` itself, so an empty opening moved to another file (`namespace acme
  {}` deleted from `f.h`, the moved block opening `acme` in `g.h`) is
  `removed acme` though both images are the same program. It is on the
  safe side and kept (`slip_cli` `enumerate`
  `wp223_post_must_open_n_in_f`).
- **A namespace's own view.** A namespace **stays** if it is listed,
  has a matching pre-existing owned opening in this observer's active
  subset of `Declared.existing_openings`, holds an existing member, or
  holds a nested namespace that stays. An
  owned namespace that stays takes the unmapped (dependency) view as its
  own unit (so untouched `using namespace acme;` and `namespace A = acme;`
  verify even when no dependency opens `acme`, and a namespace whose
  every member is listed has one unit, `acme::newlib`). When moved
  members also exist in it, it gets a view unit in the mapped view,
  named `legacy (the moved part of acme)` (`digest.md` §3.4; provisional
  wording).
- **Enclosing-namespace rows follow the entity's view** (WP-209). Any
  row of a unit's stream that writes an enclosing namespace scope
  (`ColdDeclData::lexical_ctx`, for an out-of-line definition written
  inside a namespace opening) writes that namespace — outside probe
  writing (`probe == 0`) and numbering mode — in the same view —
  mapped or unmapped — as the entity's semantic parent chain uses for
  its enclosing namespaces (`Walk::key_namespace_view`; for an entity
  with C language linkage, §3.4's C-linkage membership view for that
  declaration: mapped iff the declaration is in an owned file and its
  semantic enclosing namespace is not listed whole), rather than in the
  namespace's own view (if no anchor exists — unreachable for valid C++
  — debug builds assert and the row marks the unit indeterminate with
  `Unaccounted("lexical-ctx/no-view")`, failing closed). When a moved
  class defines a member inside an
  opening of a staying namespace (`acme` holding an existing entity),
  `lexical_ctx` writes the mapped view (`legacy`), matching the
  pre-image; when an existing or dependency class does, it writes the
  unmapped view (`acme`); any real lexical change (moving to file scope,
  to another namespace's opening, or into an unmoved namespace) still
  differs.
- **Who may write stays `owned`.** `mapped(e) := owned(e) && !existing(e)`
  governs rule 1, rule 2, `ns_table`'s member view, and R1's `route`.
  Everything about who may write (`decide_owned`, `only_by_inclusion`,
  `records::facts`, rebuilt accounting, and the counts of §9.2) still
  reads `owned`. In WP-146's ownership lists (`own_lists.rs`), a
  program-wide existing entity has its key formed unmapped (while
  `as_if_owned` would map it), so it appears as a `fixed` `M` entry.

**Limits of `existing`, all failing closed** ("Open questions"):

1. An existing entity renamed or relocated in the same run (no rule
   applies to its own key), and a rule on a member of an existing entity
   (its parent is written in mapped terms, without the existing lists, so
   it cannot match and fails closed:
   `rules/existing/member-of-existing-renamed`).
2. An existing entity whose own key holds a namespace-level reference
   the edit redirected (`decltype(legacy::h(t))` to `acme::h`): the
   probe misses, so it is keyed as moved (`rules/existing/probe-redirected`).
3. Two identical repeatable declarations, or two local entities of one
   key, one existing and one moved, in one file
   (`rules/existing/local-one-file-both`).
4. A typedef or alias of one name under both roots in headers no observer
   includes together (program-wide by WP-146 ruling 4).
5. A declaration with C language linkage in an existing opening of a
   namespace that is not listed whole counts as a mapped member of the
   namespace (its key has parent `c_linkage`).
6. A reference from existing code that now names more than it did
   (`using namespace acme;` where `acme` gained moved members, under the
   key's other reading): WP-143's, unchanged.
7. **Closed by WP-172 (map-phase enumeration).** `slip parse --owned`
   records per-file `OwnedList` blobs in section 43 of every `ok` map shard
   (`spec/model.md` §8.12), and `slip declare` with an `enumerate` line
   (§2.3, `spec/exec.md` §8.8) enumerates `Declared.existing` and
   `Declared.existing_local` over every observer of the plan via two
   order-independent passes (`slip_reduce::existing`), collapsing born-new
   target namespaces to whole entries (W1–W6) while expanding shared or
   amended namespaces to per-member entries.
   - **What a generated list is:** a deterministic, complete enumeration of
     every owned pre-image candidate that a namespace rule of the `DECL`
     would otherwise rename, computed from the set of distinct `OwnedList`
     blobs of the plan's round-0 `ok` map shards (with `v > 1` multi-blob
     unions per file), plus any `existing` lines and minus any `unlisted`
     amendments, in normal form.
   - **What a generated list is not:** it is not in the trusted base of
     verification (the keys remain a function of the post-image and the
     `DECL`, identical in every observer, and a stale list is caught by
     `<store>/existing/<declared id>` before verify starts and still fails
     closed if run); it does not weaken limits 1–6, 8, or 9; and an observer
     without an `ok` map shard contributes nothing (counted in `skipped` and
     reported on stdout and in `--existing-list`).
8. A local existing entity whose file is renamed in the same run: its
   `Declared.existing_local` entry carries the pre-image subject path, so
   the post-image's new path does not match and the entity is keyed as
   moved (fails closed).
9. A member of a **produced space** (a namespace whose own key a rule
   produces — a chained source namespace such as `acme` in
   `relocate legacy => :: acme`, `relocate acme => :: modern`, or a
   partially flattened source such as `llvm::cl` in
   `relocate llvm::cl => :: llvm` — or a non-target namespace beneath one)
   that **stays** behind rather than moving: `enumerate` cannot know which
   members stay, so it leaves the produced space unlisted by default (fails
   closed). List staying members by hand with `existing`, or opt in for the
   space with an explicit `members <namespace>` line (and `unlisted` for
   its moving members), together with `kept` (§2.3). Opting in an enclosing
   produced space (`members acme`) does not opt in a nested unnamed
   namespace (descendants stay in the produced scope); its staying members
   must either be listed by hand with `existing` and `kept`, or the unnamed
   namespace itself opted in via
   `members <namespace>::(anonymous namespace)` (its display name) and
   `kept`, otherwise they fail closed.

A pre-existing entity that a rule would capture is caught by the same
comparison: if the pre-image already had an entity with the key a rule
matches, the post-image's entity of that key is mapped away, and the
pre-image's unit has no counterpart (`removed`, and `added` under the
mapped key), **unless it is listed** in `Declared.existing` or
`Declared.existing_local` (above).

### 2.2 Exemptions

The form of the declaration determines the scope of `changed` (WP-470).
The key must still exist in both images.

| Declaration | Recorded scope | Comparison |
|---|---|---|
| Standalone `slip declare` and `slip verify --declared`, including `<order>` | `whole_entity`, DECL 1–6 | The named entity may have any digest. Using this exemption is by outcome, with the entity listed. |
| An edit set's in-force `Exempt` | `site`, DECL 7 | Compare the holder outside the exact place (§4.5). Acceptance is by outcome. |

Reduction records the scope before it drops places from the key list.
A supplied `check --declared` can narrow the edit set's keys. The check
publishes that subset with site scope before dispatch. Reading a stored
version 7 through another command preserves its scope. Workers never
infer scope from the presence or absence of a matching place. No key of
a site-scoped list enters the whole-entity exemption list.

For a standalone declaration, the user takes responsibility for every
change within that entity. The verdict's `used` keys identify actual uses.
The report names each entity by key and counts its observers (§7.1).
An unused entry leaves the tier alone. An edit set never grants this
authority, even if no place can be mapped.

The other two lists retain their meanings.
- `created`: a unit with this key may be absent from the pre-image.
- `removed`: a unit with this key may be absent from the post-image.

Absent means that the image has no unit of the key at all, declared or
derived. An entity that one image declares and the other derives (an
explicit specialisation removed, whose uses now instantiate the primary
template; or one added where the template was instantiated before) is
in both images: it is neither created nor removed, it is `changed`
(§4 step 4).

Nothing else is weakened. A created entity that changes how an existing
name resolves, or a removed one that something still referred to, changes
the digest of the unit holding that reference, which is not exempt. An
exemption that an observer did not need is not an error for that observer
(the entity may not be visible in it); one that **no** observer needed is
reported for the run (§7).

Exemptions are by key. A unit keyed by content (`digest.md` §3.3) cannot be
`changed`: changing it removes one key and adds another.

### 2.3 Declared changes by name

A `Declared` holds keys, and nobody writes a key by hand. `slip declare`
(`spec/exec.md` §8.8) makes a `Declared` from a text file by resolving
names in the two images. It is outside the trusted base: what it produces
is the data of §2, which the report prints, and a wrong rule cannot make
two different programs compare equal (§2.1).

**Two claims, kept apart** (WP-220 fix round 2). C1, verification: the
post-image is the pre-image modulo `Declared`. It is the trusted base's
(`slip_digest`, `slip_verify`, the `Declared` reader), and every entry of
`Declared` is checked exactly, or the run is not verified: a `kept` key
included (§9.2 "Every kept key is proved"). C2, conformance: `Declared`
says what the policy says (each `stay` target bound to pre-image keys in
`kept`). C2 is `slip declare`'s and its writers', outside the trusted
base; its refusals below are early, friendlier copies of checks the
trusted base makes anyway. `slip declare` resolves no C++ names: a line
binds a unit by byte equality with its display name, or by unit id
(`@<hex>`, `spec/model.md` §3.1). A writer binds a policy's `stay` target
to unit ids with `slip units --name` over the pre-images (`spec/exec.md`
§8.9: the fold's designator index, `spec/migrate.md` §7), else to the
units whose display name is byte-equal to the whole target; resolving
the targets no designator binds is a Kiln query (KQ2, "designated
members"). A writer that cannot bind a `stay` target reports it as a
rejection, never drops it.

A namespace-scope using-declarator has a designator (`spec/migrate.md`
§2.2, `how = using_decl`): the namespace that holds it and the name it
introduces, from Kiln's record of the using-declaration. `stay legacy::g`
over `using dep::g; int g(int);` in `legacy` binds both units, and keeps
the using-declaration where it is; each declarator of `using dep::f,
dep::g;` is its own unit, bound by its own name. A using-directive, `using
enum` (and the enumerators it brings), a shadow and a using-declaration at
class or block scope have none: `stay legacy::Red` with `Red` only
through `using enum` binds nothing (`unbound no_unit`).

**The text.** UTF-8; a byte order mark at its start is skipped. A line that is empty, or blank, or whose first
character after blanks is `#`, is ignored. Every other line is one of

```
relocate <entity> => <parent> :: <name>
changed  <entity>
created  <entity>
removed  <entity>
kept     <entity>
stayer   <entity>
placed   <entity>
existing <entity>
enumerate
members  <entity>
unlisted <entity>
```

- The first word is the keyword; blanks (spaces and tabs) separate it from
  the rest, and the rest is trimmed of blanks at both ends.
- `<entity>` is `[<kind>] <text>`, `<text>` or `@<hex>`. `<text>` is
  taken literally: it is a unit's name as §6 `name` renders it
  (`ns::f(int, char *)`); no splitting, no normalising, no "contains". The
  optional `[<kind>]` is the name of a key kind (`digest-kinds.md` §3.1:
  `[function]`, `[using_declaration]`), for a name that units of two kinds
  share. `@<hex>` (WP-220 fix round 2; design 224r §2) is 16 to 64
  lowercase hex digits and takes no kind: it names the one **unit id**
  (`spec/model.md` §3.1) of the line's set of records that starts with
  them, through `slip_model::unit_ref::resolve`. A record's unit id is
  `Record::unit_id`, from the function the fold's unit keys take theirs
  from (`slip_digest::query::unit_id_of`): a program-wide record's is its
  `KeyId`; a TU-local record's (`model.md` §3.1: internal linkage, or no
  linkage of its own in an unnamed namespace, as a using-declaration in one; a
  local record of
  WP-144 that is neither, such as a using-declaration elsewhere, is named
  by its `KeyId`) is `local_unit_key(KeyId, f)`, `f` the file of its first
  declaration in its translation unit; and the line then binds the record
  (its `KeyId`) as a name would. **A stated limit** (review of P-b,
  finding 5): the line carries the `KeyId`, so the TU-local units of one
  `KeyId` in different files are not kept apart: `@` of one keeps them
  all, and an image that keeps one and moves another is rejected, the
  right pairing too. It fails closed
  (`known_limit_tu_local_at_split_across_files_rejected`). None: `NoUnit`, and
  when the digits start the raw `KeyId` of TU-local records the message
  lists their unit ids and files (a raw `KeyId` of a TU-local unit never
  binds); two or more:
  `Ambiguous`, listing the full 64-digit unit ids. It names what display
  names cannot (two units of one name, one kind and two keys) and spares a
  writer that holds keys the round trip through names. The test harness
  passes a policy's `stay @<hex>` here as written (`Binding::Id`): this is
  the fold's resolver (`unit_ref::resolve`) over another set, every
  pre-image record (part, derived and dependency units included) where the
  fold's `@` sees owned ownership entities only. So a part or derived
  unit's id can bind here and be `PolicyNamesNothing` in the fold; the
  planner then refuses first, and it fails closed (re-check b of P-b, N-1).
- For `relocate`, the rest is split at its first ` => `. The right side is
  split at its last `::`; what follows, trimmed, is `<name>`: an identifier
  (`[A-Za-z_][A-Za-z0-9_]*`), or `=` for "the name it has". What precedes,
  trimmed, is `<parent>`: an `<entity>`, or empty for the global namespace.
  So `:: acme`, `acme :: g` and `acme::g` are all read.

**Records.** A **unit record** of an image is, for a unit of it, its
`KeyId`, its `Key` (the record the id is the digest of, `digest.md` §3),
its name, whether its key is a fallback key (`digest.md` §10), whether
the unit is local (WP-144: not a namespace and `!is_program_wide`), and,
for a local unit, the sorted, deduplicated subject paths of the files its
declarations lie in (expansion location, matching `Walk::existing`). The
records of an image are those of the observers the command selects, each
digested once per table below. A name **resolves** in a set of records to
the one `KeyId` that every unit of that name (and kind, if given) has.

| Line | Resolved in | With rules |
|---|---|---|
| `relocate`, its `<entity>` | the pre-images | none |
| `relocate`, a non-empty `<parent>` | the post-images | none |
| `changed`, `removed`, `kept`, `stayer`, `existing`, `members`, `unlisted` | the pre-images | none |
| `created`, `placed` | the post-images | the rules (and `existing` lists, after `enumerate`) this file gives |

**`kept` and `placed`** (WP-220 fix round 2; design
`spec/landed/verify/WP-220.md`). The two claims one keyword used to carry
have a line each, and nothing falls through from one image to the other:

- `kept K` names a **pre-image** entity that stays where it is: in every
  observer no entity reaches `K` through a rule, and an entity that has
  `K` has it as its own, unmapped key (it may live in a namespace a rule
  says the owned members left: the `direct` exemption of §9.2). Resolved
  in the pre-images with no rules, like `removed` (under the rules, a
  chained rule would map a pre-image `acme::y` onto `legacy::y`). A stayer
  the edit moved binds here, and verify finds it stale (`via`, §9.2): a
  finding, not a refusal. A name no pre-image unit has is `NoUnit`; when a
  post-image unit has it, the message says "write `placed` if the edit
  adds it".
- `placed K` names a **post-image** entity that lives, on purpose, in the
  namespace a rule leaves (a compatibility declaration): resolved as
  `created` is, its key written in `created` (it may be absent from a
  pre-image) and in `kept` (verify proves it `held` somewhere, never
  `via`). An entity created in the old namespace needs `placed`; `created`
  is not a `direct` exemption.

A stayer the edit only respells (a using-declaration whose qualifier is
requalified, and its shadows) keeps its pre-image key under the rules and
is `kept` or `stayer`, not `placed` (WP-220 fix round 4).

Refused (`Refused` unless stated), each with its own message, at the
line: a `kept` or `placed` unit **not fit** to be kept (a namespace: "a
namespace is not kept: name its members"; a key whose parent is not a
namespace or the root, such as a class member, an enumerator, a
specialisation or friend keyed under its template or class: "it follows
its class or template"; C language linkage or a builtin: "its key holds
no namespace"; a parent with no record: fail closed); a key both `kept`
(or `placed`) and `removed`; a key a rule of the file produces
(`H(to_parent, kind, to_name, disc)`: the entity a `relocate` line moves,
or the namespace a namespace rule leaves); `kept` or `placed` in a file
with no rule. A key both `placed` and `created`, or both `kept` and
`placed`, is `Duplicate`. The `Declared` reader refuses the same lists
(§2 row 3a), so these are early copies of the trusted base's checks.
(`crates/slip_cli/tests/declare.rs`, `wp220_kept_refusals`,
`wp220_placed`, `wp220_entity_by_key_prefix`;
`crates/slip_cli/tests/verify_wrong_images.rs`, the `wp220_kept_*`
fixtures.)

**`stayer`, and what covers a stayer** (WP-220 fix round 4; design
220r2). `stayer K` names a pre-image unit a plan says stays. It is the
line a writer that holds a stay set uses (the verify harness,
`crates/slip_refactor/tests/common/verify_cli.rs` `stayer_lines`; `slip
migrate` §12.1), and such a writer writes one per key of the set, as it
is: it decides nothing about a key. `slip declare` resolves the line in
the pre-images with no rules and writes the key's **cover** into
`Declared.kept`:

- a key whose parent is a namespace or the root: the key;
- a key that follows an owner (a specialisation keyed under its template,
  a member, an enumerator or a hidden friend keyed under its class, an
  entity keyed under a function): the nearest unit of its parent chain
  whose own parent is a namespace or the root. A unit keyed under an owner
  cannot leave the owner's namespace (clang 19: "function template
  specialization of 'f' not in a namespace enclosing 'legacy'"), and
  removing it is a finding, so the owner's key, proved by §9.2, covers it;
- any other key (a namespace, C language linkage or a builtin on the
  chain, a chain with a link that has no record or that does not end
  within the records' count): the key itself. §9.2 finds it `unfit` and
  the run is not verified.

So every stayer is proved by its own key, proved by its owner's, or the
run is rejected; no stayer is without a key in `Declared.kept`. `slip
declare` checks this before it writes the container: a stayer whose
cover is not in `Declared.kept` is an error of the command (`slip:
declare: stayer <key16> is covered by no kept key`, status 2, no
container). A `stayer` line is refused only as `NoUnit`, `Ambiguous`,
`Fallback`, `Duplicate` (its cover is also `placed`), or `Refused` where
the reader would refuse the container (its cover is produced by a rule or
is also `removed`; the file has no rule). It is not refused for its kind.
Two stayers of one cover, or a stayer beside a `kept` of that key, are
one entry. Standard output has, per line, `stayer <key16> [<kind>]
<name> pre => <cover16> <own|owner|unfit>`. (`crates/slip_cli/tests/declare.rs`,
`stayer_cover_*`, `stayer_refusals`, `stayer_uncovered_is_refused`;
`crates/slip_cli/tests/verify_wrong_images.rs`, the `unobserved_owner_*`
and `unobserved_c_linkage_stayer_*` fixtures.)

**C language linkage.** A C-linkage entity is a member of every namespace
one of its declarations is in ([dcl.link]), and qualified lookup finds it
only there ([namespace.qual]); its key holds no namespace, so one key
cannot say where its declarations are. A C-linkage stayer is therefore
`unfit` and the run is not verified, until the walk counts its
declarations one by one (§8).

**Binding a policy `stay` target** is C2's and needs a Kiln query (KQ2,
"designated members"). Until then the harness's binder is fix-up (ledger
row 83): a target binds the pre-image units whose display name it is (or
is, before the parameter list, when it has none), and a target with no
parameter list then claims every pre-image unit whose `Key` name is that
of a unit it binds, whatever its parent, each as a `stayer` line. That set
contains whatever the target designates (overloads, an inline namespace's
members, a block-scope `extern`, a hidden friend, a using-declaration and
its shadows); a claimed unit the edit moved is stale (§9.2), and one that
stays is held. A target that binds no unit is a rejection (`unbound
no_unit`), never dropped.

**The `existing` line** (WP-144). Names an owned entity or whole named
namespace that was already in a target namespace before the edit (§2.1,
"Entities that were already there"), resolved in the pre-images with no
rules:

- A **named namespace** gives one key in `Declared.existing` (listing the
  namespace whole).
- A **program-wide entity** gives its key in `Declared.existing`.
- A **local entity** gives one `ExistingLocal { key, file }` entry in
  `Declared.existing_local` per file a pre-image record of it lies in
  (the union of `Record.files` across all matching records of that key).

A line whose entity is not a namespace and is a dependency entity in a
selected observer is `DependencyEntity` (a named namespace opened by both
a dependency and owned code may be listed whole to list its owned part,
§2.1). A named namespace matched by a `relocate` line's rule (mapping its
parent chain through the file's rules) or enclosing (or equal to) a rule's
target parent chain (where moved entities arrive; a rule whose matched
entity merely lies under the listed namespace and moves elsewhere is
accepted, because the rule still applies to that entity and the
namespace's remaining members are existing), an unnamed namespace, a
non-namespace entity whose key's parent is not a namespace (a class
member, an enumerator, a global-scope entity, a C-linkage entity, or a
builtin: the walk never asks `existing` about them) or has no pre-image
record (such as a function-local static union's implicit constructor), an entity that is
local in some pre-images and program-wide in others, a local entity with a
declaration in no file (or a non-canonical path), and any `existing` line
in a file without a namespace rule (`existing without a namespace rule`)
are `Refused`. A second `existing` line for one entity is `Duplicate`.
Line order between `existing` and `relocate` does not matter.

**The `enumerate`, `members`, and `unlisted` lines** (WP-172 Stage 2).

- `enumerate` takes nothing after the keyword and may appear at most once
  (`Duplicate`). A file with `enumerate` and no `relocate` line that gives
  a namespace rule is `Refused` (`enumerate without a namespace rule`).
  When present, `slip declare` enumerates `Declared.existing` and
  `Declared.existing_local` from the plan's round-0 map shards
  (`spec/exec.md` §8.8, `slip_reduce::existing`) and unions them with any
  explicit `existing` lines in normal form (dropping entries covered by a
  whole-namespace entry) **before** resolving `created` and `placed` in
  post-images. A space whose own key a rule produces (`(to_parent, kind,
  to_name, disc)`), and every space and entity beneath it, is not listed by
  `enumerate` (chained and flattening namespace rules) — **except** a
  descendant that is itself a rule's target (`matched` and not itself
  produced), which resets the produced scope so expanding moves (such as
  `relocate outer => outer :: inner`) and nested targets beneath a chained
  source (such as `relocate legacy2 => acme :: sub` beneath chained `acme`)
  still enumerate pre-existing members and born-new descendants under that
  target. Members of a chained source or partially flattened namespace that
  stay behind rather than moving are not listed by default (§2.1 limit 9):
  list them by hand with `existing`, or opt in for that space with an
  explicit `members` line (and `unlisted` for moving members), together
  with `kept`.
- `members <entity>` names a namespace (resolved in the pre-images with no
  rules) that `enumerate` must not list whole (W5), enumerating its members
  instead. In a produced space's scope (a produced space or a descendant
  whose scope has not been reset at a matched target), an explicit
  `members <entity>` line overrides `Produced` for that space alone (its
  descendants stay in the produced scope), enumerates its own non-produced,
  non-unlisted members, and is reported both in `--existing-list` and on
  standard output (`members <key, 16 hex> <name> <entries>`, printing `0`
  entries when the space is not moved, is `unlisted`, or is a moved
  overridden space whose members are all produced or `unlisted` (or has no
  direct members), `spec/exec.md` §8.8);
  the implicit parent expansion of a non-namespace `unlisted` entity never
  overrides `Produced`. Without `enumerate` it is `Syntax` (`members
  without enumerate`); naming a non-namespace, or a namespace listed whole
  by (or beneath) an explicit `existing` namespace, is `Refused`; a second
  line for one namespace is `Duplicate`.
- `unlisted <entity>` names a namespace or a direct member of a namespace
  (resolved in the pre-images with no rules) that `enumerate` omits (for a
  namespace, climbing to all spaces and entries beneath it; for a
  non-namespace entity inside a namespace that would otherwise be listed
  whole, expanding its enclosing namespace to members so only the named
  entity is omitted). Without `enumerate` it is `Syntax` (`unlisted without
  enumerate`); a non-namespace entity whose key's parent is not a namespace
  or has no pre-image record (a class member, enumerator, specialisation,
  function-local entity, global-scope entity, C-linkage entity, or
  builtin), an entity or namespace also listed by
  `existing`, or an entity or namespace beneath a hand-written whole
  `existing` namespace is `Refused`; a second line for one entity is
  `Duplicate`.

**The rule of a `relocate` line.** Let `K = (parent, kind, name, disc)` be
the `Key` of `<entity>`, and `P'` the new parent: `root` for an empty
`<parent>`, else `unit(id)` of the entity it names. The line gives

```
Rule { parent: m(P'), kind, name: N', disc,  to_parent: parent, to_name: name }
```

with `N'` the identifier given (`name` itself for `=`), and `m` the mapping
of §2.1 computed from the post-image's records: `m(root)`, `m(c_linkage)`
and `m(builtin)` are themselves; `m(unit(id))` takes the `Key` `k` with that
id, replaces its parent by `m(k.parent)`, applies the rules of the
`relocate` lines **above this one** as `RuleTable::map` does, and is
`unit` of the id of the result. A discriminator on the way is not mapped:
a new parent whose own discriminator mentions a relocated entity gets a
rule that does not match, which verification then reports as differences.
So a line whose new parent another line relocates comes after that line,
and `slip declare` refuses the other order (`Order`, below).

**Order.** Each level of the chain `m(P')` looks up in the rules above
(the `Key` of the level, its parent already mapped) is a **probe** of the
line. A `relocate` line one of whose rules matches a probe of a line
above it, `(parent, kind, name, disc)` equal, is the error `Order`,
reported at that later line and naming the earlier: the earlier line's
parent was resolved without the later rule. With this check every file
`slip declare` accepts gives one rule table, and so one `rules_id`,
whatever the order of its lines: a rule that matches no probe of a line
above it changes no level of that line's chain, so the line's `m(P')` is
the one the whole table gives; the other lines' rules do not depend on
order; and `Duplicate` is a property of the set of rules. (Tested by
permuting the lines of each case into every order: each is either
refused with `Order` or gives the one table, `crates/slip_cli/tests/
declare.rs`.)

**A function a class template befriends without defining it.** A friend
declaration of a function (or function template) in a class template's
pattern that does not define it is its own entity, keyed in that class,
and is not followed to the function's rule (`spec/landed/digest/
WP-103.md`, fix round 3, finding 2). For a `relocate` line whose entity
is such a function and whose `<name>` changes the name, `slip declare`
also writes, for each such friend declaration of the pre-images (same
kind and name, in a class whose nearest enclosing namespace is the
function's parent, named `<class>::friend ` followed by the function's
name as its record gives it, qualified (`n::A::friend n::f(int)`, the
display name of a friend function below; before WP-111's review the
unqualified name was matched, and a function of a namespace got no such
rule)),

```
Rule { parent: m(F.parent), kind, name: N', disc: F.disc,  to_parent: F.parent, to_name: F.name }
```

with `F` the friend declaration's `Key`. The friend stays in its class,
so a line with `=` writes none. A line that gives one of these rules
again (`relocate A::friend f(int) => A :: g`) is accepted, in either
order; one that gives another rule with its match is `Duplicate`.

**An entity with C language linkage.** Its key's parent is `c_linkage`
whatever namespace declares it (`digest.md` §3), so moving it between
namespaces changes no key: it needs no line; a line given is accepted and
writes none. Renaming it does: for an
`<entity>` whose `Key` has the parent `c_linkage`, the line's `<parent>`
is resolved and checked like any other (it says where the declaration
is, and a name that resolves to nothing is an error), and the rule is

```
Rule { parent: c_linkage, kind, name: N', disc,  to_parent: c_linkage, to_name: name }
```

So `relocate legacy::c_fn(int) => legacy :: c_fn2` and `=> :: c_fn2`
give one rule. The row that needs it is the rename of a C function to a
builtin's name (`docs/wp/WP-109.md`, sketch 11): the front end then
treats the calls as the builtin's, which the callers' units show. What
C sources and the linker see of such a rename is §8's. Such a line's
parent looks nothing up in the rules above (its rule does not depend on
it), so it has no probe (**Order**). A line that moves the function
without renaming it (`relocate legacy::c_fn(int) => acme :: c_fn`, or
`=`) is the one that needs none: its parent is still resolved and
checked, and it writes no rule (the rule would be an identity rule,
which §2.1 refuses, and beside a rename of the function it would hide
the rename, WP-111 review F1). `slip declare` says so on standard error,
one note per such line (`spec/exec.md` §8.8); `Resolved.unwritten`
lists their line numbers.

Both answers to a line that changes no key are meant, and they differ
for a reason. For an entity with C language linkage the line is a true
statement about the source (the declaration moved) that needs no rule,
because its key does not hold the namespace: a note, no rule. For any
other entity a `relocate` whose target is its own source declares
nothing (`relocate n::C => n :: =`): it is the error `Refused` (an
identity rule).

**A namespace split in two.** A namespace rule says that the owned
members of the namespace moved together. A namespace whose members went
partly to `acme` and partly to `acme2` is not declared by two namespace
rules (`relocate legacy => :: acme` and `relocate legacy => :: acme2`
produce one key, which no table holds, §2.1: `Duplicate`); it is
declared per member (`relocate legacy::a => acme :: =`) or per nested
namespace. The per-member declaration verifies, and a member moved to the
other half than its line says is a finding (`crates/slip_cli/tests/
declare.rs`, `loop_namespace_split_per_member`;
`crates/slip_digest/tests/rules/stale/split-per-member`,
`split-per-member-wrong-half`).

**Errors**, each naming the line number. One error is reported: the
first `Syntax` error in file order if the text has one; else the first
error in file order among the `relocate`, `changed`, `removed`, `kept`
and `existing` lines; else the first among the `created` and `placed`
lines, which are resolved last because they need the rules (and
`existing` lists) the file gives:

| Error | When |
|---|---|
| `Syntax` | an unknown keyword; a missing `<entity>`; a `relocate` without ` => `, without `::`, or with a `<name>` that is neither an identifier nor `=`; an unknown `[<kind>]`; an `@` entity that is not 16 to 64 lowercase hex digits, or has a kind |
| `NoUnit` | the name resolves to no unit; the message lists up to eight unit names of the set that contain the text's last component |
| `Ambiguous` | units of that name have more than one `KeyId`; the message lists their kinds |
| `Fallback` | the unit has a fallback key: there is no `Key` to make a rule from, and no stable key to exempt |
| `NotRenamable` | `relocate` with an identifier for an entity whose `Name` is not an identifier |
| `Duplicate` | two `relocate` lines give rules with one `(parent, kind, name, disc)` (one entity relocated twice to one place, or two entities of one kind and discriminator relocated to one place; two overloads to one name have two discriminators and are not); two `relocate` lines give rules that produce one key (one entity relocated to two places, a namespace split by two namespace rules: §2.1, "One way to each key"), the message naming the earlier line; two lines of one exemption list (or two `existing` lines) give one key; a `placed` key also `created` or `kept` (a stayer's cover included; two stayers of one cover, or a stayer and a `kept` line of it, are not `Duplicate`). Reported at the later line |
| `DependencyEntity` | `relocate` or `existing` whose entity is not a namespace and is a dependency entity (§2.1, rule 1) in some selected observer's pre-image under the run's files (a namespace is not refused: a `relocate` rule applies in the owned view, §2.1 rule 2, and a whole-namespace `existing` entry lists its owned part, §2.1) |
| `Order` | `relocate` one of whose rules matches a probe of a line above it (**Order** above); the message names that line |
| `Refused` | `kept` or `placed` as **`kept` and `placed`** above says; `stayer` as **`stayer`, and what covers a stayer** says; `relocate` whose rule §2.1 refuses (`Rule::refusal`: `specialisation`, `partial_specialisation`, `resolved`, `default_argument`, or an identity rule, except C language linkage where such a line writes no rule); or `existing` for a namespace matched by a `relocate` rule or enclosing (or equal to) a rule's target parent chain, an unnamed namespace, a non-namespace entity whose key's parent is not a namespace or has no pre-image record (such as a class member), an entity that is local in some pre-images and program-wide in others, a local entity with a declaration in no file (or non-canonical path), or any `existing` line without a namespace rule |

A file with no line gives `Declared::none()`.

**The run's files.** A rule renames owned entities only (§2.1), so the
container `slip declare` writes carries the run's files, from its
`--owned` and `--readonly` (`spec/exec.md` §8.8): real paths, which are
subject paths. A `relocate` line needs them: a text with one and no
`--owned` is a usage error, with no default (knowing less never accepts
more, and "the roots" by default would make a dependency's entity
renamable by accident). The `created` lines are resolved in records
walked with these files, and so are the `placed` lines. Whether an entity
is a dependency entity is decided on the pre-images, each file by the
subject path of its real path, as the verify job decides it on the
post-image; an entity that is one in any selected observer is one. An
`--owned` entry that covers no file a selected pre-image read is a
warning (`spec/exec.md` §8.8).

**Interface.** The records come from the walk (`slip_digest::records`,
which is trusted base only in that it must not disturb the walk); the
text and its resolution are `slip_cli::declare`, pure functions over
records, so that they are tested without a parse.

```rust
// slip_digest::records
pub struct Record {
    pub id: Digest,              // the unit's KeyId, as `digest` gives it under `rules`
    pub key: Option<Key>,        // the Key whose id that is; None for a fallback key
    pub kind: KeyKind,
    pub class: GroupClass,
    pub name: String,            // §6.1
    pub indeterminate: bool,
    pub local: bool,             // WP-144: not a namespace and `!is_program_wide`
    pub files: Vec<Vec<u8>>,     // WP-144: for a local unit, sorted deduped expansion-location subject paths
}
/// One record per unit that `digest(input, …)` has under `rules`, sorted by
/// `(id, name)`. `Err`, naming the unit, if a unit that has no fallback key
/// gets a `Key` whose id is not the unit's `KeyId`: no record is guessed.
/// `read_only` is the run's read-only files, as `Options::read_only`
/// (`digest.md` §11); not read when `rules` is empty.
pub fn records(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
) -> Result<Vec<Record>, String>;
/// By unit KeyId under the empty table: the units of dependency entities
/// under `read_only`, and of friend declarations in a templated class that
/// do not define their function. `merge` is the union of each set.
pub struct Facts { pub dependency: BTreeSet<Digest>, pub undefined_friends: BTreeSet<Digest>, pub c_linkage_rebuilt: BTreeSet<Digest> }
pub fn facts(input: &Input<'_>, read_only: ReadOnly<'_>) -> Facts;

// slip_cli::declare
pub struct Entity { pub kind: Option<KeyKind>, pub text: String }
pub enum Line { Relocate { entity: Entity, parent: Option<Entity>, name: Option<String> },   // None: the global namespace; `=`
                Changed(Entity), Created(Entity), Removed(Entity), Kept(Entity), Existing(Entity) }
pub enum ErrorKind { Syntax, NoUnit, Ambiguous, Fallback, NotRenamable, Duplicate, Refused,
                     DependencyEntity, Order }
pub struct LineError { pub line: u64, pub kind: ErrorKind, pub detail: String }
pub fn read(text: &str) -> Result<Vec<(u64, Line)>, LineError>;            // line numbers from 1
pub struct Needs { pub post: bool, pub post_mapped: bool }                 // which post-image parses the table asks for
pub fn needs(lines: &[(u64, Line)]) -> Needs;
pub struct Resolved { pub rules: RuleTable, pub changed: Vec<Digest>, pub removed: Vec<Digest>,
                      pub existing: Vec<Digest>, pub existing_local: Vec<ExistingLocal>,
                      pub existing_openings: Vec<ExistingOpening>, pub unwritten: Vec<u64> }
pub fn resolve(lines: &[(u64, Line)], pre: &[Record], post: &[Record]) -> Result<Resolved, LineError>;   // no facts
/// `facts`: the pre-images' (`slip_digest::records::facts`, merged), for
/// `DependencyEntity` and the rules of undefined friends.
pub fn resolve_with(lines: &[(u64, Line)], pre: &[Record], post: &[Record], facts: &Facts) -> Result<Resolved, LineError>;
/// `post_mapped`: the post-images' records under `resolved.rules`.
pub fn finish(lines: &[(u64, Line)], resolved: Resolved, post_mapped: &[Record]) -> Result<Declared, LineError>;
```

## 3. What is compared

**Shards.** The pre shard is the observer's shard of phase `map`; the post
shard is its shard of phase `verify`, round `r` (the `r`-th application of
edits). Which round the pre shard is of is a parameter of the job (§5.2
step 0). Both must be `ok` and carry a `digests` section of the same
`scheme`, the one this build of `slip_verify` implements; and the post
shard's digests must have been computed with the rule table `rules_id`
(§5 records it). In each of the two `digests` sections the groups must be
strictly ascending by `(class, file)` and `tu` must be `tu_digest(groups)`
(`digest.md` §11): §4.1 step 1 trusts `tu` and does not recompute it. When
`alt` is present, its `groups` and `alternates` must be strictly ascending,
every `AltGroupSum` must name a determinate group of `groups`, and `alt.tu`
must be `tu_alt_digest(groups, alt.groups)` (`comparable`, WP-143). The
scheme is checked for the pre then the post image, then the other
conditions per image, pre first.

**Units as a multiset.** The units of an image are the triples `(key,
digest, flags)` of all its groups; a triple that occurs in `n` groups has
multiplicity `n`. (Only a unit keyed by content can occur in two groups of
one class: the same `static_assert` written in two files.) Declared units
and the units of the `tu` group are compared together as the **declared
multiset** `D`; derived units as the **derived multiset** `V`.

## 4. Comparison

Let `Dp`, `Dq` be the declared multisets of the pre and post shards.

1. **Indeterminate.** Every key that has a unit with the indeterminate
   flag in `Dp` or in `Dq` is one finding `indeterminate`, also when the
   key has units on one side only. The key takes no further part, no
   exemption applies to it, and it is never in `used` (§6).
1a. **Alternates** (WP-143). For each declared or `tu` group `(class,
   file)` present in both images whose post-image group has alternates in
   `post.alt.alternates`, let `Pg` and `Qg` be its unit sets (by `(key,
   digest)`) in the pre and post images. An alternate `(a, b)` of that
   group applies when `a` is a **determinate** unit of `Qg` and `b ∈ Pg`
   (an indeterminate `a` has no alternate). Replace `Qg` with the set
   ```
   Qg' = (Qg − {a : a ∉ Pg and b ∈ Pg}) ∪ {b : b ∈ Pg}
   ```
   each unit once (flags 0 on any unit added by `b`), and form `Dq` from
   the `Qg'` sets in place of `Qg`. Every decision reads the original
   `Pg` and `Qg`, and the removed set `{a : a ∉ Pg}` is disjoint from the
   added set `{b : b ∈ Pg}`, so `Qg'` is independent of the order of the
   alternates. An alternate only acts within its own group (never against
   a `b` in another file), never removes `a` when `a ∈ Pg` (preserving
   C6), and adds `b` even when `a ∈ Pg` (matching C7). Steps 2 and 4 run
   on `Dp` and this `Dq`.
1b. **A friend that an instantiation defines** (WP-631; `digest.md`
   §2.1a). Every key that has a unit with flag bit 4 in `Dp` or in `Dq` is
   one finding `side_effect_unplaced`, also when both images have the same
   unit. Kiln's tables say in which top-level declaration a class was
   completed, but not where inside it, nor its order against the
   initialization of variables, nor whether a compiler may instantiate it
   later. Images that agree there can still differ in value, so the friend's
   presence refuses. This step comes before step 1,
   so the key has no `indeterminate` finding. No exemption prevents the
   finding, step 2r does not see the key, and step 5 never accepts an
   observer that has one, whatever file declares the friend, a read-only
   one included.

   One friend is one finding. If only one image has the friend at all, its
   own key would give `removed` or `added` in step 2; the finding of this
   step takes the place of that row, which is neither listed nor counted.
   A `changed` row of the friend's own unit is another fact (its text
   differs) and stays.

   *Not for an unchanged observer* (§5.5). In the overlay form an observer
   whose post-image has the `inputs` of its pre shard, byte for byte, and
   whose pre shard is of no base image, is the program it was: this step
   gives it no finding. The other steps are as for every observer.

   *What the step does not look at.* An earlier instantiation can also change
   the order in which instantiated variables are initialized; this step does
   not look at that, and such an image can be accepted (WP-631).

   *Limit of `slip migrate run` and `slip rename`.* An observer that has a
   friend defined in a class template and declared outside it, with the
   class instantiated, is refused whatever the change to a file it reads
   is, a move or a rename. `slip rename` then writes nothing. In ordinary
   mode and with `--site-ladders`, `slip migrate run` publishes
   no edit of a file that such an observer reads, for any reader of the
   run, right or wrong. The edits of other files can still be published:
   the run builds and verifies a new image without the withheld ones, for
   every reader (`wp631_what_a_refused_reader_leaves_is_judged_again`). With
   `--judged-control` nothing is held back file by file. The search can try
   another spelling at a site, which can remove a friend that only the
   image after the move has. If a reader is still refused, nothing is
   published (WP-942). With `--back-out` what moves in
   its own file stays (WP-636), and the other edits can still be published
   (`wp631_the_engine_and_a_reader_with_a_friend`). A rename
   moves nothing, but a new name can make another function a candidate of a
   call, and looking at that candidate can instantiate the class earlier
   (`wp631_a_rename_that_instantiates_the_class_earlier`: 7 becomes 50, in
   one program with g++ only). Right images are lost with the wrong ones
   (`right_programs_that_the_rule_costs`,
   `wp631_right_renames_that_the_rule_costs`). In real code no reader had
   such a friend: 0 of 157 in the LLVM Support slice and 0 of 398 in the
   closure of `support`, before or after the move, and 0 of 300 in a sample
   of all of LLVM, read as it is (a friend that only an edited image
   instantiates is not counted there). A stage that places the friend
   instead would need a record the front end does not give: for each class
   specialisation its place in the order of the unit's instantiations and
   initializers, the chain of requesters up to written code, and for each
   link whether the language demands the instantiation there or the
   compiler may make it later. The location Kiln records
   (`SpecInfo::point_of_instantiation`) is not enough: for two of the four
   renames of that test it is the same for the class in both images (values
   printed, C++17, C++20 and C++23), and for a class instantiated for a
   candidate's parameter it is invalid.
2. **By key.** For each other key `k`, let `P(k)` and `Q(k)` be the
   multisets of digests of that key in `Dp` and `Dq`, and let
   `R(k) = P(k) − Q(k)` and `A(k) = Q(k) − P(k)` be their differences as
   multisets: what only the pre-image has of the key, and what only the
   post-image has.
   - both empty: no finding.
   - both non-empty: finding `changed`, unless `k` is in whole-entity `changed`.
   - only `R(k)` non-empty: finding `removed`, unless `k` is in `removed`.
   - only `A(k)` non-empty: finding `added`, unless `k` is in `created`.

   Each exemption list prevents only its own kind: `changed` only
   `changed`, `removed` only `removed`, `created` only `added`. A
   prevented finding puts `k` in `used`; an exemption whose key had no
   finding of its kind is not used.

   A key normally has one unit on each side, and then this is the obvious
   rule: equal, different, gone, new. Several units of one key arise only
   from a content-keyed unit written in several files (equal digests, a
   multiplicity) and from merged namespaces that are not the same (unequal
   digests). Of two copies of one `static_assert`, deleting one is
   `removed`, not `changed`: the rule is stated on the differences so that
   what is equal on both sides never decides the kind of a finding (§4.1
   depends on that).
3. **Derived units.** A site-scoped key still has its step 2 finding.
   Neither whole-entity exemption nor step 2r consumes that finding.
   §4.5 can accept a direct holder and its specialisations separately.
   An unaccepted finding in either group still counts.
   Let `Vp`, `Vq` be the derived multisets. Every key
   that has a unit with the indeterminate flag in `Vp` or in `Vq` is one
   finding `derived_indeterminate`, and takes no further part. For each
   other key, with `R(k)` and `A(k)` as in step 2: if both are non-empty,
   finding `derived_changed`. If only one is, an unmatched substitution
   attempt (flag bit 3) gives `derived_changed` too. Otherwise the key is **emitted** when
   that image has a unit of it marked "emitted unreferenced" (flag bit 1,
   `digest.md` §11; WP-155) whose digest is one of the non-empty set's
   (`R(k)` or `A(k)`) and whose group's sum differs from the other
   image's (§4.1 `G`; a group whose sum is the other image's holds the
   same units, and none of them is one only that image has). The flag is
   part of no digest and no sum. An emitted key is one finding,
   `derived_only_pre` when it is `R(k)` and `derived_only_post` when it
   is `A(k)`, once per key whatever its multiplicity (counted:
   `verify.derived.only_pre.emitted`, `verify.derived.only_post.emitted`).
   Any other such key is **no** finding; it is counted
   (`verify.derived.only_pre` when it is `R(k)`,
   `verify.derived.only_post` when it is `A(k)`), once per key whatever
   its multiplicity. No exemption applies to a derived key, so `changed`
   on a key does not prevent `derived_changed`, and `removed` or
   `created` does not prevent `derived_only_pre` or `derived_only_post`.

   **A body without a unit of its own** (WP-611). Every body the front end
   holds, written, defaulted, implicit or instantiated, is compared in
   at least one unit (`digest.md` §2.2 "Every body is in at least one unit", which
   names the four shapes that are compared more than once): its
   entity's, or that unit's `definition` or `default_argument`; and where
   the entity has no unit, the nearest one around it. So a written member
   of a local class or closure is compared in the unit of the function,
   variable or template that holds the class, and a changed selection in it
   is a `changed` (or, in an instantiation, `derived_changed`) finding
   there. A member of a local class that the front end supplies, implicitly
   or by `= default` on its first declaration, has a derived unit under the
   class; the finding is `derived_changed` on its `definition`, for example
   `g()::local(0)::L()::<definition>` when a defaulted constructor selects
   another constructor of a member. A lambda in a written type or a
   template argument is a derived unit under its user too, and the finding
   is `derived_changed` on the closure, `g()::local(0)`, or on the member the
   front end supplies in it. The user's `<operands>` row beside it, when there
   is one, is a finding of its own. A body
   in no unit makes `<order>`
   indeterminate (`digest/body-unheld`), and the reader is not verified.
   That cause alone does not reject at the publication gate (`migrate.md` §8).
   The mark is read on derived units only: a declared unit that carries
   it (the walk marks declared and derived units alike) changes nothing
   in steps 1, 2 and 4.

   **Recorded part differs** (WP-609). What the walk cannot record it
   writes into the digest as a constant ([digest](digest.md)). The
   digests of two indeterminate units are therefore equal when all that
   was recorded is equal, and different only when something recorded is
   not. An `indeterminate` or `derived_indeterminate` key is counted in
   `verify.findings.recorded_part_differs` when it has indeterminate units
   in both images and each image has a digest among them that the other has
   not. A `derived_indeterminate` key is counted there too when one image
   has every unit of it that the other has and beyond those an **emitted**
   one (above), complete or not: the definition is in one image only, and a
   program can miss it although nothing names it. Only the publication gate
   reads the counter (`migrate.md` §8); the verdict, its findings and the
   outcome tier do not.

   Any other key with an indeterminate unit in one image only is not
   counted. If
   the other image has a complete unit of the key, the two digests differ
   by the constant alone, whatever the program says. The post-image can lose
   a record without a change: only its walk decides who owns a declaration,
   and a skipped `#if` group of a read-only file that asks for an owned macro
   makes its `<order>` indeterminate and not that of the pre-image (§2.1).
   If the other image has no unit of the key, there is nothing to compare
   with. Without the mark the program is taken to reach the definition by a
   use only, which is a row of its own. That is not so for the two known
   wrong shapes that the mark does not see (digest.md §11, "The mark"): there
   the finding is not counted, or there is none, until WP-711.

4. **Declared on one side, derived on the other.** Where step 2 would
   give `removed` for a key that has a unit in `Vq`, or `added` for a
   key that has a unit in `Vp`, the finding is `changed` instead, unless
   `k` is in whole-entity `changed`. `removed` and `created` do not prevent it and
   are not used by it, and step 3 does not count the key in `only_post`
   or `only_pre` and gives it no `derived_only_pre` or
   `derived_only_post`, marked or not (a `derived_indeterminate` or
   `derived_changed` of step 3 stands beside it). The two units are not compared: one is
   what was written and the other what the front end made, and their
   streams differ by construction. "Has a unit in `Vq`" is read on the
   differences, as steps 2 and 3 are: `Vq(k) − Vp(k)` is not empty (for
   `added`, `Vp(k) − Vq(k)`), with `Vp(k)` and `Vq(k)` the multisets of
   digests of the key in `Vp` and `Vq`, so that §4.1 holds for it. On
   what the walk produces the two readings are one: a key with a
   determinate declared unit has no derived unit in the same image,
   since a second entity of one key is a collision (`digest.md` §3.4),
   so `Vp(k)` is empty where step 2 gives `removed`. The walk does not
   mark two runs as a collision (`crates/slip_digest/src/units.rs`
   `collides`), and neither breaks this: a run made only of namespace
   units, since a namespace is always in the `tu` group (`digest.md`
   §11), so a namespace key is never in `V`; and a run of the kinds a
   scope may repeat (a using-declaration, a `static_assert`, a friend
   and the others of §3.4) whose digests are all equal, since such a
   unit is keyed by its content under its parent, and a derived one has
   an implicit instantiation for its parent, which no declared unit has
   (an explicit specialisation makes its members declared). Were such a
   key in `D` and `V` of one image all the same, the reading on the
   differences is still the one that holds through groups, and a unit
   of `V` that both images have equally is no difference to report. (WP-108: read as
   "`Vq` has a unit of the key", step 4 gives `changed` over all groups
   and `removed` through `G` for a key whose derived unit is the same in
   a group outside `G`.) `pre`, `post` and `file` are those of §6 for a
   finding about `D`: one of `pre` and `post` is present.

Steps 1 and 2 are over `D` and step 3 over `V`, independently: a key set
aside in one is not thereby set aside in the other. (A key is in both
only if an entity is declared in one image and derived in the other, or
by a collision.) Step 4 is the one place they meet.

**Why step 4.** Every reference to an entity is written by its key. An
explicit specialisation `template <> int pick<int>() { return 2; }` and
the implicit instantiation of `template <class T> int pick() { return
1; }` for `int` have one key. Remove the explicit specialisation and
every caller of `pick<int>()` now calls another body, and no caller's
digest moves: the key it wrote is the same. Without step 4 the declared
unit would be `removed`, which a tool that deleted the specialisation
on purpose declares, and the instantiation would be a derived unit on
one side only, counted and not reported: `verified`, for a program that
returns another value. The argument below ("a derived unit on one side
only is not a difference") holds for a key that the other image does
not have at all, and that is all it is used for now. The exemption that
fits is `changed`, and it says the right thing: this entity is in both
programs and is not the same.

The observer is **verified** when there is no finding.

5. **Verified by outcome** (WP-342, WP-350; design note
   `verified-by-outcome`, stages 1 and 2). After steps 1 to 4 and 2r, over **all** the findings (not a
   verdict's first `limit`), an observer with at least one finding is
   `verified-by-outcome` when R1 to R5 all hold. The verdict stays
   `mismatch`, the observer's state and the run's verdict do not change
   (§7), and the tier is recorded in the shard's `by_outcome` section
   (`model.md` §8, id 49) with the counters of §7.2. The rules, checked in
   the order R5, R1, R2, R3, R4, each failing closed:
   - **R1. Findings.** Every finding must have a key. Rule S takes the
     `changed` and `derived_changed` findings it accepted (§4.5) out
     before R1 to R5 run on the rest, and waives them under the cause
     `declared_site`. A whole-entity declaration cannot waive a `changed`
     finding by site, even when all counts agree. Apart from the dropped
     nominations below, each remaining finding must be
     `derived_indeterminate` and pass R2 to R4, or be the `indeterminate`
     of a matched pending default (WP-486 below). In particular, emitted
     `derived_only_pre` and `derived_only_post` findings still refuse the tier.

     For a shard with section 49 the run's fold accounts for the uncapped
     findings kind by kind, so that no source covers a finding of another:

     - `removed` and `added` each equal the number of cleared pairs.
     - `indeterminate` equals the matched pending defaults.
     - `changed` plus `derived_changed` equals `verify.sites.accepted`
       (zero if absent) plus the number of cleared aliases (below).
     - `derived_only_pre` and `derived_only_post` are zero.
     - `derived_indeterminate` is the rest. With the matched defaults, the
       accepted sites and twice the number of pairs it must equal the
       verdict's total. The shard stores no separate count for it.

     No sum may overflow. Beside a pair, a listed finding is `removed` or
     `added` exactly when its key is that side of a pair.

     A namespace-scope using-directive can lose part of its nomination
     when the image requalifies uses individually. Its reading changes
     from `Ref::unit(k)` to `Ref::part(k, view)` (§2.1), so its content key
     changes. The nomination describes a route into lookup. The lookups
     themselves are compared in their own units. R1 accepts the
     `removed` and `added` findings for that same directive by outcome
     (WP-492) under all three conditions below.

     1. Kiln gives an exact witness list for **every** occurrence of the
        matched post-image key in this observer (`slip_digest`
        `Output::nomination_witnesses`, Kiln `spec/ast.md` §18.16.7).
        A missing, incomplete or unknown answer fails, even with no
        recorded gap reason. No sample or pre-image answer suffices.
     2. No witness reaches a moved declaration (the owned entities whose
        keys the rule made, as for WP-255). Thus each exact list is empty.
     3. Every other finding passes its own rule, including each other
        dropped pair, and R5 holds for the observer. Another reader of the
        same header must establish the tier independently.

     To match, use the digest walk's written directives. For each partial
     occurrence the resolved namespace's own key must equal its unmapped
     view key. Reuse the whole-reading stream and content-key construction
     of §2.1, substituting only `Ref::unit(k)` for that reading, with
     the directive's own parent. The resulting key must equal the
     removed key. The unmapped parent must also equal the mapped parent.
     Require one added key per removal and equal occurrence counts in
     every subject file. Positions are report data only. A different
     nominee, moved enclosing namespace, second candidate, missing
     occurrence or unresolved identity fails. A `changed` directive or an
     unpaired one has no exception. Block-scope
     directives are part of their function's digest: one whose namespace has
     another key makes the function `changed`, or its nominee unit
     (`digest-kinds.md` §11.12) where the function is indeterminate, and
     neither tier accepts that. Some closures have no nominee unit, or one
     that is indeterminate; a change there has no such finding (§8). The old
     namespace and the one it moves to have one key, so a directive at the
     other of the two is no finding (§8).

     A namespace-scope alias is matched in place. Its key is its own scope
     and name, so a target that is no longer whole (§2.1) gives one
     `changed` finding, under either side of the split. R1 accepts it when
     every occurrence of the key in the post-image, with its target read
     whole under the target's key in the owned view (the rule applied back to
     it, also where a dependency opens that namespace too), has
     exactly the digest that every occurrence in the pre-image has, and both
     images have the same number of occurrences in every subject file. An
     alias of any other namespace has another digest and stays a finding.
     No witness is asked for, because clearing the alias clears nothing that
     is written through it. Each such name has its own comparison, and one
     that finds another entity is a finding there:

     - a resolved name, also in a default argument, an initializer, an
       exception specification or a constant expression: the digest of the
       unit that writes it;
     - an unresolved name in a template, instantiated or not: the template's
       own digest, which holds what its lookup found, and each
       instantiation's derived group;
     - a constraint or a `decltype` in a signature: the key of the template,
       so the finding is `removed` and `added`;
     - a using-directive or a using-declaration that names the alias: its own
       unit or its shadows, and every unit that finds a name by it;
     - another alias: its own unit, under this same rule;
     - a macro body: the unit that each expansion is in. A body that is never
       expanded names nothing.

     So an alias that nothing uses is accepted also where what it named stays
     and only another entity moved to the namespace it now names. No value
     differs.

     It is not accepted where nothing has arrived: the owned part of the
     namespace it named is all in namespaces it does not name now. Names
     that a dependency has in the new one do not count, and neither does
     its part of the old one. Where an owned part is in no namespace of the
     translation unit, there is nothing to compare with, and the digest
     alone decides.

     An alias at block scope has no unit and is not cleared here: what is
     written through it is in the digest of its function or template.
     Section 49 lists the alias as a pair with
     `removed` equal to `added`, with its sites, and its one finding counts
     as `changed` in the accounting above, beside `verify.sites.accepted`.

     WP-250 and WP-255 still count nomination findings independently
     (§7.2). For the publication gate, `changed` using-directives and
     `removed`/`added` pairs matched by scope and nominee
     (`Output::directive_nominees`) can count as clear. That census alone
     never establishes the outcome tier.
   - **R2. Kind.** In each image whose walk has the key indeterminate, every
     unit of the key is of key kind 34 (`substitution`), or (stage 2,
     WP-350) every unit of the key is of key kind 35 (an operand unit) and
     one of its causes is `unaccounted kiln/spec-row-miss`: Kiln framed
     every miss the unit owes as a discarded or failed substitution with
     no key made (`digest.md` §2.4, coverage item 2). Any other frame, or
     a frame Kiln adds later, is `unsupported kiln/spec-row-miss` and
     keeps the unit out here. Stage 2 also needs that step 2r accepted no
     pair in the observer: step 2r reads rows a miss may lack, and which
     pattern a miss belongs to is not compared, so no miss is waived
     beside an accepted pair (stricter than the design note's "no pair
     whose pattern's template is the miss's specialisation"). The other
     operand exception is an inherited pending default (WP-508 below).
     Instantiations and `<order>` (whatever the class of its miss) must
     be determinate and equal. The only exception for declared units is
     WP-486 below.
   - **R3. Causes.** In each image, **every** cause of the key (the
     every-cause record of `digest.md` §2.5, WP-341) is in W1, the causes
     Kiln declares it did not record: `unaccounted substitution/unaccounted`,
     `/diverged`, `/delegation-unlinked`, `/unkeyed` and `/row-miss`; on an
     operand unit admitted for a miss, it is `unaccounted kiln/spec-row-miss`
     only, so any other cause beside the miss fails here. A matched
     pending default admits only its single cause below. Never
     waived: a reader failure (any cause of another class or word,
     `error`, `collision`, `unsupported …`, `pending …`), a key with no
     account (`substitution/no-account`), an outcome the kind does not
     allow (`substitution/outcome`), an attempt with a lookup set that is
     not whole (`substitution/lookup-incomplete`), and every other
     `substitution/…` cause.
   - **R4. Recorded evidence equal.** The units of the key over the groups
     of `G` (§4.1), as multisets of `(digest, flags)`, are not empty and
     are equal in the two images. A key on one side only, or with another
     digest or flag, fails. (Groups outside `G` hold the same units in
     both images.) One exception (WP-299): a key that step 3 lists as an
     indeterminate failed attempt it decided, whose units are in one image
     only and are each a failed attempt (flag bit 3), holds R4. The
     decision is the evidence that the selection the attempt fed is the
     same in both images; R4 reads the flags again rather than trust the
     list alone.
   - **R5. Preconditions**, on both shards: the counters
     `digest.instantiated.unheld` and `digest.operands.names.unclaimed`
     are present and 0, and no key of either walk carries a sentinel cause
     of a table that is not whole or keys that are off
     (`substitution/off`, `/prefix-keys`, `/module-keys`,
     `/module-keys-left-out`, `/incomplete`, `/local`, `/kind`), or the
     cause of a lookup whose set can lack a candidate
     (`/lookup-incomplete`): the same one can be missing in both images.
   - Every indeterminate key of either walk is a finding, and every
     finding outside the matched pairs has an indeterminate key in some walk (§4 steps 1 and 3);
     inputs that disagree leave the observer out.

   **Matched pending defaults (WP-486).** The exception to R1 to R3
   applies to an `indeterminate` finding on a declared function or
   specialisation. Both walks must have the same key and kind and
   exactly the cause `unaccounted ParamData/flags-default-arg-pending`.
   For the instantiated or merged declaration each walk takes, in
   parameter order, the indices of the parameters where Kiln records
   both `default_arg == None` and `DEFAULT_ARG_PENDING`. These lists
   must be nonempty and equal. R4 still requires equal unit digests
   and flags on both sides, without its one-sided exception. R5 and
   every other finding still have to pass.

   Both images must be complete and free of errors. The verify job
   admits only an `ok` parse on each side, including the pre-image
   reparse. `slip_kiln::parse` takes the completed value and error
   count from Kiln's front-end report. A withheld or cut-short result
   cannot supply that value. An error anywhere in the unit prevents
   `ok`, including a failed default instantiation or an incomplete
   class whose deferred declarations were never replayed.

   **Kiln assumptions.** This rule relies on Kiln WP-5474,
   `spec/ast.md` §16.10 and the cases in
   `crates/kiln_driver/tests/default_arg_pending.rs`.

   - **Materialisation on use.** A function produced by instantiation
     can defer a default until the first use that needs it. Each
     use materialises the expression on the corresponding parameter or
     diagnoses an error. This includes unevaluated operands (`noexcept`,
     `decltype`, `sizeof` and `requires`), exception specifications,
     default member initialisers and uses between redeclarations. Failed instantiation
     restores the pending pair and emits an error. Class replay either
     finishes or leaves an error. Neither failure can qualify here.
   - **Clang `enable_if` attribute (Kiln WP-5494).** When the condition
     reads a deferred default, Kiln materialises the expression before
     deciding whether the candidate is enabled. The pending bit can remain
     set. A present expression contributes no pending slot. For example,
     when a rename adds `::fresh(int)` to argument-dependent lookup in
     `sizeof(fresh(T{}))` and changes the selected overload, strict
     verification must report a mismatch or refuse the image.
   - **Inheritance.** A merged declaration that writes no default can
     inherit a deferred one. For an explicit specialisation of a function
     or member, read the pair on its first declaration. Later declarations,
     including a separate definition, can say `(None, clear)` in either
     case. That pair describes only that declaration. The strict stream
     and the definition tree retain a pending first declaration when the
     chain supplies no expression. A default materialised before the
     specialisation was written can already be present on the first
     declaration.
   - **Import.** A module declaration image may defer a parameter's
     default until its bodies are available. Kiln replays the default
     for a specialisation that needs it. A materialised imported pattern
     already carries the expression.
   - **Pair semantics.** Setting the expression leaves the pending bit
     unchanged. `(Some, set)` records a materialised deferred default,
     `(Some, clear)` an expression never deferred on that declaration.
     Compare both expressions normally. Generic lambda call operators
     can be eager or lazy depending on the closure's scope. The same
     pair rule applies in either case.

   Equal `(None, set)` pairs therefore mean only that neither corresponding
   parameter has an instantiated default to compare. The selected
   constructor can have one while a deduction guide has none, as can a
   concrete member specialisation while its pattern has none. Compare
   those expressions and the written pattern as before. Default template
   arguments are outside this rule.

   The section counts each such key under cause
   `ParamData/flags-default-arg-pending`, kind `default_argument`,
   naming the function in the template census. Verification by outcome
   leaves the mismatch and the finding in place.

   **Operands of matched pending defaults (WP-508).** An operand
   unit inherits every cause of its parent (`digest.md` §2.4). The
   inherited pending cause on a `derived_indeterminate` finding passes
   R2 and R3 only when all four conditions hold.

   1. On both images the operand key is exactly
      `Key::operands_of(owner.key).id()` for the same declared owner.
      No rule maps that part independently. The printed name has no
      role in the match.
   2. That owner's own `indeterminate` finding qualifies under WP-486
      in this comparison, including equal kinds, equal nonempty pending
      positions, its sole cause, exact R4 and complete error-free parses.
   3. The operand's own R4 multisets are nonempty and identical,
      including flags. Neither key can take the one-sided exception.
   4. Both walks record only operand units for that key and exactly
      the inherited pending cause. An additional cause on either side
      disqualifies the operand, whatever its origin.

   Otherwise the ordinary rules and refusal counts still apply. The
   report counts the qualifying operand under the same cause beside
   `default_argument`, with kind `operands`. Both findings count
   under the matched function in the template census. The strict
   verdict remains a mismatch.

   Each accepted pair contributes two keys under
   `nomination/clear`, kind `using_directive`, and no template. The
   section carries both keys and every post-image site. An accepted
   alias contributes its one key, with kind `namespace_alias`.

   The section lists the waived keys (the verdict's `total`), per
   `(cause, kind)` how many keys carry the cause (the cause without its
   class word, with Kiln's key kind word or `sentinel` for a substitution
   and `default_argument` for a matched pending default), and the
   16 templates with the most waived keys (keys descending, then name) and
   how many more there were; an operand unit counts under kind
   `operands` and, as its template, the entity whose operands it holds.
   For an inherited pending cause the judge uses the matched owner's
   existing name. The digest names the operand separately only for the
   waivable miss because nested alias templates can make a printed
   signature exponential in the source. The census depends only on the
   findings, the walks, the groups and the number of step 2r pairs.

   **Causes** (WP-279). Every `indeterminate`, `derived_indeterminate` and
   `side_effect_unplaced` finding whose key a walk has indeterminate names its *cause*: the
   first cause the post-image's walk records for the key (`digest.md`
   §2.5, §10 "Every cause is kept": the one the walk met first) when that
   walk has the key indeterminate, else the pre-image's. The causes form
   one closed set, the walk's own: a cause is printed as its class, a
   space and, for every class but `error`, `collision`,
   `undeclared_local` and `visibility_by_use`, its word: `unsupported
   <word>`, `unaccounted <word>` or `pending <area>`, each word one of
   the static words of `slip_digest` (`Cause`, `cause_word`), which this
   step neither adds to nor renames. A finding neither walk has (inputs
   that disagree, R5's last item) has no cause, and the report counts it
   under `null`, never in another cause's row. The cause is informational:
   no rule, state or verdict reads it. It goes in the shard's `causes`
   section (`model.md` §8, id 66) for the listed findings (the verdict's
   first `limit`), beside a `mismatch` verdict only.

   **What was not waived** (WP-279). For an observer the tier refuses,
   the `causes` section also lists, per `(rule, cause, kind)`, how many
   findings (keys) each rule did not waive. Every rule is read over all
   the findings, not only the first that failed, so the census says what
   would still refuse once one rule is lifted:
   - `r5`, once per precondition that fails, on every finding: `cause`
     the counter (`digest.instantiated.unheld`,
     `digest.operands.names.unclaimed`) or the sentinel cause, `kind` the
     image (`pre`, `post`);
   - each finding outside the cleared pairs, then, under the first of R1, the inputs check, R2, R3
     and R4 that it fails, in that order: `r1` for a finding of another
     kind (`cause` its key's cause as above, else its finding kind; `kind`
     its finding kind) or without a key (`cause` `no_key`); `inputs` for a
     key another finding has (`duplicate_key`) or that neither walk has
     indeterminate (`no_walk`); `r2` with the first cause of the image
     whose unit kinds R2 refuses and those kinds joined by `+`, or with
     kind `operands_beside_relaxed`; `r3` once under **each** cause of the
     key, in either image, that R3 does not waive, with Kiln's key kind
     word (the only rule under which one finding counts more than once);
     `r4` with the key's cause and Kiln's key kind word;
   - `inputs` per image, the keys its walk has indeterminate that no
     finding has (`cause` `no_finding`, `kind` the image).
   A walk that records no cause, or a key with no unit kind, is named
   `no_cause` or `no_kind` (never in a consistent run). The census is
   empty exactly when the tier waives the findings; it is pure, and
   changes no verdict.

   **Blame** (WP-287). Every determinate finding (any kind but
   `indeterminate` and `derived_indeterminate`) of a `mismatch` names a
   *class*: its kind, a space and either the reason step 3 names for a
   kept attempt ("Why an attempt is unproven") or its *field*, the
   first place where its two units differ:
   - `no_pair`: the finding is not a `changed` or `derived_changed` with
     a unit on each side (one side only, a name, a removal);
   - `untraced`: no trace of the key's unit on one side (§6.1, the
     traced keys), or no mark at or before the first differing byte;
   - `declared_and_derived`: the key has a declared and a derived unit
     on one side, so its trace is ambiguous;
   - else the name of the trace's last section that starts at or before
     the first byte where the two streams differ (a substitution unit's
     `head`, `slots`, `rows`, `edges` or `attempt`, `digest.md` §2.5),
     and without one the node of the trace's last mark at or before that
     byte (a Clang node class, or the key kind of the unit's first mark).
     Only the pre-image's trace is read, and only these names are used.
   The traces are those of §6.1, over the traced keys, which add to the
   located keys the keys of up to the first 256 `changed` and
   `derived_changed` findings with a unit on each side; tracing changes
   no digest, so the extra keys change no comparison. The shard's
   `blame` section (`model.md` §8, id 67) has the classes of every
   determinate finding (how many findings of each), and, for the listed
   findings (the verdict's first `limit`), the field of each determinate
   finding with a key and the reason of each kept attempt (a
   `derived_changed` finding).
   It is informational: no rule, state or verdict reads it.

**Step 2r — relaxed pairs** (WP-187, WP-189). After step 1a (when present) and before
emitting a `changed` (step 2, not step 4) or `derived_changed` (step 3) finding
for a non-indeterminate key `k` in `D` or `V`: if `k` is not exempt by
`changed` (in `D`), each image has **exactly one unit** for `k` (multiplicity 1
in `P(k)` and `Q(k)`, and in `R(k)` and `A(k)`, of the same `GroupClass`),
neither image has an alternate for `k`, both units have a `RelaxedUnit`
(`digest.md` §8.1) matching `(class, key, digest)`, their `relaxed` digests are
equal, and every site passes, then the pair is an **accepted difference**
recorded in `Comparison::accepted` (and no `changed` or `derived_changed`
finding is emitted). Each changed set site records `flags` (`model.md`
§8.11): `exposed` (bit 0), always set since WP-189's `non_overloadable` and
`constraint_spine` interims were retired at Kiln pin `fba458ceb` (a reader
honours a record without it), and `main_file` (bit 1) when some element
passed by the main-file exemption alone. `owned` (bit 2) records that the
template is defined in owned text in both images under the effective
closed-world premise. A site passes when its strict payloads are equal; or it is
a set site (`keep == false`) accepted under **condition 1** (a namespace rule
with non-zero `rule_use` in this observer) and **condition 2** (each side's
`payload` matching `payload_digest(count ‖ sorted, unique elems.ref_bytes)`,
and every differing element carrying a mapped key outside `created` and having
`scoped == 5` as an element the post-image has and the pre-image lacks (a
gained existing destination member: a gain the edit did not create, §8's
limit), or (`scoped == 1` with `hider` true on the lacking image's
lexical chain, failing closed on any `using namespace` directive on that chain,
`clear` true on the chain of the image that has it, and none of the hider's
declarations (`hider_refs`: the hiding namespace's members with the site's
name) in the set of the image that has it: the hider alone made the
difference, and the hider's own declarations, which then differ, are judged
by their own `scoped`; `digest.md` §8.1, WP-189 FR5 WA-fr5-u, FR6 WE1: a
using-directive or using-declaration in the global namespace, which the
chain walk does not read, lets the image that has the element reach the
hider too);
`scoped == 2` (a **mover**, `digest.md` §8.1) as an element the pre-image has
and the post-image lacks (a **lost mover**: the mover is in the post-image but
its set no longer holds it, WP-189 FR3) or as one the post-image has and the
pre-image lacks (a **gained mover**: the edit moved the mover's declaration
before the template, or added it, WP-189 FR4), and `scoped == 3` (a
non-moving member of a source namespace, `digest.md` §8.1) as an element the
pre-image has and the post-image lacks, never pass by `hider`, and pass only at
a site written in the observer's
**main file** in both images (`RelaxedSite::main`: the site's expansion is in
the main file's own buffer, not in an inclusion of any file, the main file
included; the **main-file exemption**, WP-189 FR2 MF3, FR3, FR4: every
instantiation of a template defined there is in this translation unit, so
`sel` covers them all, and an observer that `#include`s that file sees the
site in an inclusion and keeps it strict). The exemption is granted only
when no other translation unit can include or import the main file, by the
front end's facts, and is withheld when they do not say so (fail closed,
WP-189 FR4): not when the job compiles it as a header or a header unit
(`-x c-header`, `-x c++-header` in either spelling, a header extension
without `-x`, `-fmodule-header`, `-x c++-*-header`), precompiles it
(`--precompile`), emits a precompiled header (`-emit-pch`) or writes a
module file (`-fmodule-output`), or compiles it as `-x c++-module`; not when
its module declaration makes it a module interface unit or a partition
(interface or implementation; a `module m;` implementation unit cannot be
imported and keeps it); and not when its path as the command names it, or
its real path, lacks a source extension (`.cpp .cc .cxx .c++ .cp .C`, case
as written: so `.h .hh .hpp .hxx .inc .ipp .tcc`, module-interface
extensions and an extensionless file are refused, even with `-x c++`).
The closed-world premise also admits the same lost and gained
`scoped == 2` and lost `scoped == 3` elements for a template defined in
owned text in both images. At such an owned site a lost pre-image
`scoped == 4` (a mover at a site whose context stayed) also passes.
A gained `scoped == 4`, a gained `scoped == 3` and `scoped == 0` never
pass. The `scoped == 1` hider conditions apply unchanged. These rules
still require equality of the relaxed digest, including the selection
rows in both images); or it is a string site with equal non-empty `marks`, equal
`spaces` ([WP-929](landed/verify/WP-929.md): the white space inside each marked
name is where it was, counted from the name's last token) and
every claim holding in both parses of this observer, with or without a
namespace rule (WP-285: no step of G-str's argument reads a rule; what the
rule supplied in the migration is the claim's mapping, and a claim carries its
own key). Without a namespace rule step 2r compares string sites alone: no set
site passes (none is recorded). Step 3 decides a failed attempt with or
without one (WP-289: the attempt rule reads the walk's places and the
holders' units, never a rule). If every site passes yet no site's strict payloads
differ, the strict digests could not have differed and comparison fails with
`CompareError::RelaxedNoSiteDiff`. A statement site (the operator list of a
dependent range-for, `digest.md` §8.1, WP-876) passes only when its payloads are
equal. Its elements have no class, and no exemption lets the list differ. Where the
relaxed digests are equal and only the classes of the elements, or a statement site
that differs, refuse, the row is marked sets-only. It stays `changed`:
its key is in `Comparison::sets_only` (WP-875), which `verdict` ignores. Only a
pair of `D` is marked, and only if no site refuses for another reason: a set with
`keep`, a payload that its elements do not give, no used namespace rule, or a
string. A run that compares compiled code may ask it about the reader then
(`spec/landed/migrate/WP-799.md` §1).

**The form of a callee** (WP-973; `digest.md` §8.1). A site at the callee of a dependent call has
the form of the callee, which the relaxed digests have not. If it is bare in one image and
written with a path in the other, the site never passes. It refuses like the classes of the
elements, so that the row is marked sets-only and stays `changed`, if all of these hold:
- both images found the same at the definition: the payloads are equal, the set is not empty and each
  element has a key;
- each payload is the one of its elements, `keep` is not set, and a namespace rule is used.

The row is `lost` if the image after the edit has the path, since the arguments add nothing there,
and else `gained`. Any other difference of the form refuses the row for good: a path in both images
with another spelling or another set, and a form in one image alone. The selections of the
instantiations are in the relaxed digests as for every set site. An instantiation that selects another
function makes them unequal, wherever it is needed, and the row is not marked.

For a plain name (WP-1038) the selections are in the form (`picks`). Their rows have to be equal in
both images, or `sole` holds in both: each instantiation then calls the only function of the one set.
Two callees of one form have to have equal rows.

A pair of `V` is never marked. Where only the classes of the elements, or a
statement site that differs, refuse one, its row is a `derived_changed` like any
other (counted in `.refused.site`), and its key is **not** in
`Comparison::found_differs` (WP-908), which `verdict` ignores. That list has the key
of each other `derived_changed` finding but those of a failed substitution attempt
(each unit that only one image has bears the flag): a pair with unequal relaxed
digests, without a `RelaxedUnit`, with an alternate, with several units or refused
by another site, each pair of a comparison without step 2r's context, an attempt that
only one image has beside a unit that is none, and an operand unit in one image only. Of such a row the records do not say that only what could be
found differs, so equal code does not accept the reader
(`spec/landed/migrate/WP-908.md`). Nor has it the key of a successful substitution
whose units differ only in candidates that were tried and dropped, by the role that the
front end gives each delegation (`slip_digest::Output::kept_parts`, part of no digest
and no shard; WP-937, `spec/landed/verify/WP-937.md`): its finding stays. It has the key
of a `derived_indeterminate` finding
whose units differ too, but not one that differs in failed attempts alone: what an
undecided walk did write is decided. And it has keys
without a finding: the walk lists the derived units with a key of their content that
are members of a class (`slip_digest::Output::contents`, part of no digest and no
shard), and of a class that has some in both images, each key that one image alone has
is in the list. Step 3 counts such a key and does not report it.

**Assertion pairs** (WP-877). A class of `D` can have member sites (`digest.md`
§8.1). With equal relaxed digests the two images have as many, in one order. A
site with one key in both passes. One with two keys, `gone` in the pre-image and
`new` in the post-image, is an **assertion pair** if all of these hold, else the
class is refused with the counter named:
- `alike`: no other member site of the class has its relaxed digest, in either
  image;
- `units`: `gone` has exactly one unit in the pre-image and none in the post-image,
  `new` the reverse; both are declared, determinate, of one group class, named by no
  exemption, and have a `RelaxedUnit`;
- `operands`: the operand units of the two (`digest-kinds.md` §3.1, kind 35) are
  determinate and equal;
- `step`: the relaxed digests of the two are equal, neither key has an alternate,
  each site passes or is refused by the classes of its elements alone, and one at
  least differs.

A pair is never accepted here, also where every element passes. The key of the
class goes to `sets_only`, the pair to `Comparison::assertion_pairs`, and all three
findings stay: `changed`, `removed`, `added`. A class with another difference has
unequal relaxed digests and no pair. An assertion that no class lists as a
site (at namespace scope, in a function, in a local class) is in no pair.

`Accepted::pattern` hashes `(class, key,
frame, count, per set site and statement site: pre payload, post payload)` and excludes `sel`, so
observers with different specialisations share one `pattern` key for the
cross-observer witness fold (§9.3). `verdict` ignores `Comparison::accepted`,
as it ignores `notes`. Step 4, `removed`, `added`, `indeterminate`, the
one-sided derived rules, and §4.1 (`G` computed from strict sums) are
untouched.

An accepted pair also keeps, for each string site whose payloads differ, the text of
the literal and the gap of the printed argument (`model.md` §8.11), each from both
images: `Accepted::texts` and `Accepted::gaps` (WP-713, WP-891). A site that lacks
one of the two sides adds none. Step 2r reads neither, so they accept and refuse
nothing.

**Demands for derived units.** A derived unit exists because something demanded it
(`digest.md` §2.2): a reference, an odr-use, a constant evaluation. Most
demands are written in the stream of the unit that made them, as a
reference to the derived unit's key or as the expression that forced it,
and then a difference in the set of derived units comes with a finding on
a declared unit: if the post-image has an instantiation the pre-image
lacks, some unit of the post-image refers to it, and that unit is either
declared (it differs from its pre-image counterpart, or it is `added`) or
itself derived and present only in the post-image, and the argument
repeats until it reaches a declared unit.

That argument fails for a demand that no unit records: one made by a
substitution whose result is not kept (a default template argument of a
candidate that is discarded, a partial specialisation whose match fails
after a name bound, the operand of a `decltype` whose only trace is the
type), or by a candidate that is no longer considered at all (a call
requalified in a namespace migration loses a template candidate that
argument-dependent lookup supplied, and with it every instantiation that
candidate's substitution made; WP-153's design review, `zz153-q4`). Every
unit both images have is then equal, and only derived units are on one
side. Whether such a unit changes the program depends on the unit: an
instantiation whose code runs only when something calls or reads it
changes nothing when nothing does, and every unit that could call or read
it is compared; an instantiation the translation unit emits whether or
not anything refers to it (a variable whose initialiser runs before
`main` or whose destructor runs at exit, a `constructor` function, a
`used` entity) changes the program by being there. The walk marks the
second kind (`digest.md` §11 flag bit 1; the rule is
`spec/landed/verify/WP-155.md` §1) and a one-sided unit with the mark is
a finding. A one-sided derived unit outside the operand and substitution
attempt rules stays counted. The finding is about this
translation unit: another may still instantiate the entity, so the
program may still run its initialiser (§8).
(An indeterminate derived unit is reported even on one side only: nothing
can be argued from a digest that cannot be trusted.) What must not be
skipped is a derived unit that
both have and that differs: the same specialisation instantiated to
something else is exactly how a dependent name that resolves differently
shows up ([03](../docs/design/03-equivalence.md) §7 row 6), and no declared
unit need differ then.
The same holds of what an instantiation's definition adds: the fields,
bases and other members of an instantiated class, a function's body, a
variable's initialiser are rows of the entity's resolved unit
`definition`, a derived unit (`digest.md` §2.2), so a field or base that
differs shows as a difference of a derived unit both parses have, not
of the declared unit of the instantiation or of its class.

One kind of derived unit exists without a demand: a resolved
`exception_spec` (`digest-kinds.md` §11.2), which Kiln also resolves when
it defines the function, so a destructor declared `noexcept(false)` on
one side and with no specification on the other, never used, has the unit
on one side only and no declared unit differs. It is safe to skip because
every construct that reads a specification (a call, `noexcept`, forming
the function's type or address, a definition) makes
Kiln resolve it on both sides, so wherever the translation unit observes
the difference the unit is on both sides and differs
(`crates/slip_digest/tests/differ/_/resolved-spec-observed-both-sides`,
`resolved-spec-addr-deferred`, `resolved-spec-addr-deferred-dtor-member`).

**Known wrong: where the compilers differ.** A stated limit. Verify judges by
the front end's reading, which follows Clang. GCC also looks a name up where
Clang does not: behind an operand that failed, and at the end of the unit,
where it instantiates a function that Clang instantiated at its first use. A
function that only such a lookup finds can change a value with GCC alone, and
no unit records that lookup. If a failed attempt has a row that names the
namespace of a class that moves, and a read-only file opens the destination of
that class, the attempt differs for that reason alone (`digest.md` §2.5) and
refuses the image, unless the selection it fed is shown unchanged (below).
Otherwise nothing refuses the image, also when one attempt holds the whole of
the lookup.

The known forms are in the table, all of them constructed programs. In each a
read-only file declares the function. But for the last three rows, Clang 19
keeps the value 7, and GCC 13 and GCC 14 change it as the table says. The value
changes for one of three reasons:

- *trying*: the check has the same answer, but to try a candidate has an effect
  of its own. It instantiates the class of the parameter, and that defines a
  friend function, or starts a static member whose initializer has a side
  effect. Without that device the value stays with every compiler.
- *check*: the check itself has another answer with GCC, and nothing else is
  needed.
- *list*: the check has another answer with GCC, but not for a name: both
  compilers find the function. `{}` reaches the class of its parameter only by
  an explicit constructor. GCC counts that candidate and finds the call
  ambiguous ([over.match.list]/1, CWG 2856), and Clang drops it.

| The function | The lookup | GCC | Reason | Published by | Program |
|---|---|---|---|---|---|
| in the namespace the class leaves, and nothing opens the destination | behind an operand that failed | 50, 7 | trying | every mode | `source` |
| the same, declared behind the use | at the end of the unit | 9, 7 | check | every mode | `source_late` |
| in the destination of a second `relocate` line, and nothing opens that of the first | behind an operand that failed | 7, 50 | trying | no mode: a run takes one pair of names | `second_opened` |
| in the destination, declared before the use | at the end of the unit, for a class of another namespace that is incomplete at the use. The unit completes it behind the use, with a base that moves, and only then the destination is an associated namespace | 7, 9 | check | every mode | `other_class` |
| in the destination, declared behind the use | at the end of the unit, in the return type of a function template that is tried | 7, 9 | check | every mode | `deduction` |
| the same | at the end of the unit, in a `requires` expression of a function body | 7, 9 | check | every mode | `requires` |
| the same | at the end of the unit, in an attempt that another one asks for: a partial specialisation, an alias template | 7, 9 | check | no mode since Kiln WP-5745 | `later_class`, `later_alias` |
| in the destination | behind an operand that failed in an attempt of its own: an alias template, also with the lookup in a call of a function template, a default argument of a class template | 7, 50 | trying | no mode since Kiln WP-5745 | `alias`, `alias_and_call`, `class_default` |
| the same | behind an operand that failed, in a deduction: a return type, an array bound, a default template argument, a `noexcept` in a parameter's type | 7, 50 | trying | no mode since Kiln WP-5745 | `return_type`, `array_bound`, `template_default`, `noexcept` |
| in the destination, found by ordinary lookup: the check moves, and the class of its argument does not | behind an operand that failed | 7, 50 | trying | every mode | `ordinary_lookup` |
| in the destination, with a function of the moving namespace beside it | none that the compilers do differently | 7, 50 | list | every mode | `explicit_constraint`, `explicit_deduction` |
| in the destination, found by ordinary lookup: the check moves, and the class of its argument does not | none that the compilers do differently: each tries the function and drops it | 7, 50, and so Clang | trying | no mode | `ordinary_lookup_start` |
| in the namespace the class leaves | the same | 50, 7, and so Clang | trying | no mode | `source_start` |
| in the destination, declared before the use | none that the compilers do differently: the checks of `deduction`, `requires`, `later_class` and `later_alias` | 7, 9, and so Clang | check | no mode | `deduction_first` and so on |

"Every mode" is the ordinary one, the site ladders and the judged engine. An
inventory of the associated namespaces does not show the two forms of ordinary
lookup. Verify refuses the last three rows with a definite finding, so no mode
publishes them (`migrate.md`, the publication gate): in two of them one image
only defines the static member (`derived_only_post`, `derived_only_pre`).

"No mode since Kiln WP-5745" are nine forms that verify accepted until then. An
operand beside the one that failed, or a name behind a failed qualifier, has no
account now. The row of the attempt differs, or is indeterminate and not the
same in both images, and refuses the image. For the same cause `source`, `source_late`,
`second_opened`, `other_class` and `ordinary_lookup` are accepted by outcome
only (§7.1). They are wrong images all the same.

The ordinary mode alone publishes one more form, as *published, not verified*. In
a `requires` clause or a concept, an operand names something undeclared, and the
lookup is behind it. Such a row is always indeterminate
(`substitution/row-unresolved`), so no finding decides. A read-only file declares
the function in the destination. GCC tries it, 7 and 50, and Clang does not. The
ladders and the engine publish nothing there (`requires_clause`, `concept`).

A `constexpr` variable can have two values without a move and without a lookup
that fails. A function template has `static constexpr int s =
__builtin_constant_p(f());`, and `f` is a `constexpr` function that the unit
defines behind the first use of the template. Clang 19 and 22 give 1, and so
the front end; GCC 13 and 14 give 0, and GCC 16.1 is reported to do so. Nothing
in the digest says that the compilers disagree, and an image with the same units
is verified. If a move makes the name find such an `f`, the units differ and
verify refuses the image (`two_values`, `two_values_moved`).

The programs are in `slip_cli`'s `tests/common/failed_lookup.rs`, and a module
`failed_lookup` of `verify` and of `migrate_run` pins them
(`known_wrong_gcc_looks_a_name_up_where_clang_does_not*`,
`a_trial_with_a_side_effect_is_not_published`,
`a_check_that_flips_with_every_compiler_is_not_published`,
`a_constant_that_asks_for_a_later_definition_has_two_values`,
and for `second_opened`
`a_function_in_the_destination_of_a_second_line_is_refused_only_beside_the_first`).

This argument assumes the front end's demand is a function of the program.
The demand-independence test of `digest.md` §14 is what checks it.

An operand unit (`digest.md` §2.4, WP-156) exists without a demand
too: it is derived because an operand is written in its parent's
holders, whatever the parent's class, and its key is a function of its
parent's key alone (`Key::operands_of`; no rule maps it). Its unit has
bit 2 of its flags set (`digest.md` §11), which this step reads.

- **One side only, with a parent both images have** (in either image's
  units, declared or derived, of the keys this comparison is given): a
  finding, `derived_changed` of the operand unit, counted by
  `verify.derived.operands_one_sided` (WP-156 fix round 5, the
  coordinator's ruling on WA-A, option 2). It is never read as "the
  operand was removed".
- **One side only, with its parent on the same side only**: it goes
  with its parent. What step 2 or this step says of the parent is the
  finding, and the operand unit adds none.
- **Both sides**: compared as any derived unit; where a name in an
  operand binds another entity, the operand unit differs.

A failed substitution attempt (`digest.md` §2.5, WP-318) sets unit flag
bit 3. An attempt present on both sides with equal digests is no
difference. A successful match with the same key has a different
outcome in its stream. Indeterminacy takes precedence in either
comparison. An unmatched attempt (on one side only, or with another
digest on the other side) gives a `derived_changed` finding even when
its parent is missing or the counterpart supplies no success evidence,
except when the selection it fed is shown unchanged (WP-345,
`spec/landed/verify/WP-345.md`). That is the relaxed-pair rule
(step 2r) carried to the attempt a lost candidate leaves: step 2r
accepts a set site that lost a candidate when the selection is the
same, and this accepts the lost candidate's failed attempt on the same
evidence. The key's every unmatched unit, in each image that has it,
must be a failed attempt whose places that image's walk proves
(`slip_digest::Output::attempts`, part of no digest): every place Kiln
links the key to (Kiln §18.14.12, WP-4790) is the head row of the
construct that performed the selection (a call's or member access's
name, an operator, a converting constructor's or conversion function's
token-less row, a range-for's implicit call) and records what it
selected: it names the function, or it is Kiln's record of a built-in
operator (a well-formed `REF_BUILTIN` operator row, or a
specialisation's `SPEC_BUILTIN` row of an operator entry; WP-298,
`spec/landed/verify/WP-298.md`), and its holder
(the row's enclosing declaration, a specialisation's row's
specialisation; a template's pattern is held by the template) has a
unit the walk wrote, or is a local declaration that such a unit writes in
place: a variable, a parameter with its default argument, a closure or a
member of a local class, held by the declaration whose text it is in: a
function, a variable, a field, an alias, a concept, a class template or a
deduction guide (WP-800, digest §4.3). Any other declaration
without a unit has no holder's unit: the class or the namespace around it
does not write what a construct in it selected. Neither has a function or
`extern` variable that a body declares, nor a closure without an owner (in the
initialiser of an enumerator, in a `static_assert` outside every body). Then every unit of every
holder (its own, its operand unit, its resolved and `default_argument`
units) must be equal and determinate, accepted by step 2r (whatever its
sites were, a changed string site included: WP-289), or among no group
compared (§4.1). Those units write what each construct selected. A
holder accepted through a changed string site discharges like any
other. G-str requires a same-stream array-to-pointer decay or a proven
deferred pattern (§4.4, WP-526). A deferred call has no selection yet.
Each instantiated use is checked in its own right. The relaxed frame
still covers every row but the literal's own, so the selections in
that holder must agree between the two images. A compiler builtin that
reads the literal through a pointer (`__builtin_object_size`,
`__builtin_strlen`) leaves a string site. It is accepted although its
value changes when the call is evaluated at run time, or initializes a
variable that is not a constant. A constant here is a `constexpr`
variable, or a variable with static or thread storage duration, whatever
its type, whose initializer is a constant expression (Kiln evaluates each
since its WP-5584; one that calls
`__builtin_object_size` with type 0 or 2 on the literal is not). As an enumerator, a case
label, an array bound or the value of a constant, the changed value is a
finding, in a template for each instantiation. In a template that no
unit of the run instantiates it can be accepted, and is not listed. What reads the
literal's array itself (`sizeof`, a
reference to the array, a template deducing `N`, an array initialised from
it, a literal as a template argument) leaves no string site: the literal is then a
`changed` row of a holder step 2r does not accept, and the attempt
stays. An attempt that fails for `T = char[N]` in each image (the
stringized text changed its length) names the bound in its key only:
the selection it fed is in the holder, and the holder is the same. A
candidate that fails deduction in one image and is viable but not
selected in the other (a fail and succeed-unselected pair) leaves a
failed attempt on its failing side only, since a successful deduction
leaves no attempt unit: that failed side is discharged when its holder
is accepted, as any one-sided attempt is (the selection it fed is the
same, and the holder holds it; WP-289, test
`wp289_w1u_bound_viable_unselected_is_by_outcome`). A key
Kiln flags `PLACE_INCOMPLETE` (an `unswept:*` site, all its places rows
that record no selected function, an exemption) proves nothing; so
does a key with no place, a place that is a specialisation's own
entry, and a place whose row records no selection
(a type row, an on-demand token-less row, a row that names nothing
and is no built-in operator's record, or names what is not a
function: its entity is an equal tag at operand site 9 and in G-pat's
`sel`, whatever was selected). A built-in operator's row proves
because its holder writes the built-in operator and a selected
function differently (another expression, and no callee; a
specialisation's row is written `builtin` against an entity), so a
change between them, or of the operand's conversion, changes the
holder. The
finding then stays, and it is `derived_changed`, which step 5's R1
never waives. An attempt made inside another substitution, linked to
that substitution's key (`subst:<outer key>`), proves when every such
outer key is the same in both images or is itself proven, up the chain
Kiln records (WP-391, `spec/landed/verify/WP-391.md`). A `BaseClause`
key's `SelectionPlace::Subst(..)` links are never proving places
(Kiln §18.14.11 Rule B: `BaseClause` place links are placement-only,
with no accounting reliance): a `BaseClause` key whose only places are
`Subst(..)` answers `place/incomplete` (and any non-`Subst` place
answers `place/not-selection`), so nothing chained beneath it proves.
The rule needs
step 2r's context (`RelaxedContext`): a comparison without it keeps every
unmatched attempt a finding. The verify job gives every comparison one,
with or without a namespace rule (WP-289).

**An indeterminate attempt on one side only** (WP-299,
`spec/landed/verify/WP-299.md`). Indeterminacy still takes precedence: a
key with an indeterminate unit is a `derived_indeterminate` finding,
which this rule never removes, and it counts in neither
`verify.relaxed.attempts_*` counter. Listing an indeterminate attempt
requires a namespace rule in step 2r's context. Under that rule, when the
key's units are all in one image and every one is a failed attempt (flag
bit 3), the comparison checks its places, holders and outer keys as above.
When the decision holds, the key is listed
(`Comparison::indeterminate_attempts`, ascending). Step 5's R4 alone reads
the list; the finding stays, so the verdict, and the strict count, do not
move. A key in both images, or with a unit that is no failed attempt, is
never listed.

**Why an attempt is unproven** (WP-287). Each attempt the rule keeps as
a finding names one reason, from a closed list of fifteen
(`slip_verify::compare::UNPROVEN_REASONS`). The comparison works it out
after the decision, reading the same records in the same order as the
rule, and no rule, state or verdict reads it. It goes to the report
only (step 5, "Blame"). The reason is the first that applies, over
the key's unmatched digests, pre-image first:
- `attempt/no-context`: the comparison has no step 2r context, so no
  attempt is decided (not counted in `verify.relaxed.attempts_unproven`;
  the verify job always gives one since WP-289);
- `attempt/not-attempt`: an unmatched unit of the key is not a failed
  attempt;
- `attempt/no-feed`: the image's walk records no places for the
  unmatched digest;
- the walk's own word for why the places prove nothing
  (`slip_digest`'s attempt reasons, which this step neither adds to nor
  renames): `place/incomplete` (Kiln's `PLACE_INCOMPLETE`, or a
  `BaseClause` key whose only places are placement-only `Subst(..)`
  links under Kiln §18.14.11 Rule B),
  `place/unswept` (an `unswept:*` site), `place/none` (no place),
  `place/no-construct` (a specialisation's own entry),
  `place/no-selection` (a row that records no selection: no function
  and no built-in operator),
  `place/no-holder-unit` (a holder without a unit the walk wrote that is
  not a local declaration such a unit writes in place),
  `place/no-outer-unit` (an outer substitution without a unit the walk
  wrote), `place/not-selection` (neither a selection attempt nor a
  substitution place);
- `attempt/no-holder`: the places have no holder and no outer key;
- for the first holder whose units are not all equal and determinate:
  `holder/indeterminate` when a unit of it is indeterminate, else
  `holder/differs` (WP-289 retired `holder/string`: a holder step 2r
  accepts is the same);
- `outer/unproven`: every holder is the same, so an outer key
  (`subst:<outer key>`, WP-391) is neither the same in both images nor
  itself proven.

Why one side only with a parent on both sides is always a difference
that matters, never a removal to excuse: every binding of a name in an
operand to an entity that is not built in is written (site 9 for a name
no stream walked, `digest.md` §2.4; a specialisation's own row that
names nothing, `builtin` or `unresolved`, is written as an entry of its
own). So a change of what a name binds always leaves an entry on at
least one side: an operand unit on one side only, or a difference
inside an operand unit both sides have. The four directions are each a
case of that: a built-in operator against a function (the function's
side writes the entity, the built-in side writes `builtin` or nothing),
a function against a built-in, an unresolved name against a resolved
one, and a resolved name against an unresolved one
(pitfalls N54, subjects 1 to 3 and 4 and 5, and N55, subjects 2
and 1: `crates/slip_verify/tests/pitfalls/n54-built-in-operator-against-a-function`,
`n55-unresolved-name-against-a-resolved-one`). A parent that is not among the keys
given (§4.1's restriction to the groups whose sums differ) is in both
images with equal units, so its one-sided operand unit is a finding as
well.

**Named limit.** Three correct transforms are refused by this rule, as a
finding, rather than verified:

- replacing an operand with its value (`decltype(make(x))` replaced by
  `int`, `void_t<int>` by `void`), which leaves the operand unit on the
  pre-image's side only;
- removing a redeclaration that wrote an operand, while the parent stays;
- removing a failed attempt (WP-156 fix round 6, the coordinator's
  ruling 2): a substitution that fails on one side only (an unqualified
  call whose argument-dependent lookup tries a candidate template, made
  qualified) leaves that side a specialisation's row, a built-in
  operator in a closure the attempt instantiated, that the other side
  never makes. The operand unit of the candidate's namespace is then on
  one side only (`crates/slip_digest/tests/differ/_/subst-failed-closure-default-arg`).
  WP-345 does not lift this one: it accepts the attempt's own unit when
  the selection it fed is unchanged, not an operand unit the attempt
  leaves on one side.

A transform that needs one of them declares it through a later package,
which says what is compared instead
(pitfall N56, `crates/slip_verify/tests/pitfalls/n56-operand-replaced-or-redeclaration-removed`,
pins the first two refusals and the `differ` pair the third, so a change
to them is made on purpose).

**Named limit (WP-156 fix round 7, should-fix 3; the virtual half WA-2
is closed by WP-207).** A wrong transform can still verify for a
non-virtual member of a class specialisation both images have when
nothing uses that member: if the transform changes its signature (a
conversion function's type, a member function's parameter type:
`conv-value`, `conversion-op`, `member-fn-unused-sig` in the sixth
review), its key differs between the sides, so each side's member is a
derived unit on that side only, its operand unit goes with it (above),
and the pair is counted in `verify.derived.only_pre` and `only_post`,
no finding. An instantiated class's `<definition>` lists no non-virtual
derived members other than member templates (`digest-kinds.md` §5.5),
so no unit both images have differs. Only virtual dispatch reaches a
member without a reference to it, and WP-207 closes the virtual half
(WA-2) by writing every virtual member and what it directly overrides
into the class's `<definition>` (`digest-kinds.md` §5.5, §11.9;
`crates/slip_digest/tests/differ/_/virtual-override-flips-through-one-sided-member`).
Any use of a non-virtual member, named or implicit (a conversion),
refers to its key, so the using unit, which both sides have, differs;
this remaining non-virtual limit is harmless while nothing uses the
member.

### 4.1 Through groups

Unit lists are not normally in a shard. The comparison is carried out on
group sums first (`digest.md` §11):

1. If no group in either image has an indeterminate unit (every
   `GroupSum.indeterminate` is 0), and either `pre.tu == post.tu` or
   `post.alt` is present and `pre.tu == post.alt.tu` (`tu_alt`, WP-143),
   there is no finding and the observer is verified (`AtSums::Equal`).
   - Equal `tu` digests mean equal unit multisets, flags included except
     bit 1, emitted unreferenced (WP-155): no digest holds that bit
     (`digest.md` §11), so equal sums say nothing of it. That is
     harmless: step 3 reads the mark only on a unit of a key whose units
     differ between the images, in a group whose sum differs, and with
     equal `tu` digests there is no such key; a unit both images have is
     never read for its mark.
   - Equal `pre.tu == post.alt.tu` means every group has the same
     `(class, file)` in both images and, for every group, either the
     group has an `AltGroupSum` equal to `pre`'s sum (which requires
     `indeterminate == 0` in both images) or the group has no
     `AltGroupSum` and its written sum equals `pre`'s sum. Because
     `tu_alt` hashes every group of `post.groups`, `tu_alt` is never
     accepted when any group without an alternate differs, and never when
     any group in either image has an indeterminate unit.
   - **Mixed per-group match (empty `G`, WP-143 Fix Round 1):** if both
     `tu` and `tu_alt` differ (for instance, one group matches by its
     written sum while offering a non-matching alternate — D2 — and
     another group matches by its alternate sum — D1), step 2 below
     checks each group individually; if no group remains in `G` (every
     group in both images is determinate and matches either by written
     sum or by alternate sum), `at_sums` returns `AtSums::Equal` and the
     observer is verified. Every excluded group has `Qg' = Pg` and no
     indeterminate unit by the proof below.
2. Otherwise let `G` be the groups, identified by `(class, file)`, that
   either have an indeterminate unit in either shard, or whose sum is
   not the same in both shards and (when both shards have a single
   determinate group for that `(class, file)`) whose post-image
   alternate sum in `post.alt.groups`, if any, does not equal the
   pre-image's sum (a group present in one shard only included). An
   alternate sum is never used on a group that has an indeterminate unit
   in either shard. When `G` is empty, step 1 applies (`AtSums::Equal`);
   otherwise `AtSums::Differing(G)` is returned with `G` non-empty, and
   the rules of §4 (including step 1a) are applied to the units of the
   groups of `G` alone.

A group's **sum** is `(count, indeterminate, digest)`. The sums of one
`(class, file)` are compared as a multiset, so the computation of `G`
needs the groups in no order: a `(class, file)` present twice in one image
only is in `G`, and the comparison of units then rejects it (§4.2). With
equal `tu` (or `tu_alt`) digests `G` is the groups with an indeterminate
unit. `G` is ascending by `(class, file)`, no two equal.

Restricting to `G` is exact, not an approximation: it gives the same
findings, the same counts and the same used exemptions as applying §4 to
all units.

- A group outside `G` has no indeterminate unit in either image. So every
  indeterminate unit of either image is in `G`, and the keys that steps 1
  and 3 set aside are the same keys.
- A group outside `G` has `Qg' = Pg` after step 1a (and `Vq = Vp` for a
  derived group, which never has alternates):
  - **Equal written sums** (`Pg = Qg`): if the group has no alternates,
    `Qg' = Qg = Pg`. Even if it has alternates `(a, b)`, for every
    alternate with `a ∈ Qg` and `b ∈ Pg`, since `Qg = Pg`, we have
    `a ∈ Pg` (so `a` is not removed) and `b ∈ Qg` (so adding `b` to the
    set `Qg` adds nothing); hence `Qg' = Qg = Pg`.
  - **Equal alternate sum** (`Pg = alt_group_units(Qg, alts)` and
    `indeterminate == 0`): by construction of `AltGroupSum`,
    `Pg = (Qg − {a : (a, b) ∈ alts}) ∪ {b : (a, b) ∈ alts}`, where every
    `(a, b) ∈ alts` has `a ∈ Qg` determinate. Hence `b ∈ Pg` holds for
    every `(a, b) ∈ alts`. Step 1a therefore removes exactly
    `{a : (a, b) ∈ alts and a ∉ Pg}` from `Qg` and adds `{b : (a, b) ∈ alts}`:
    ```
    Qg' = (Qg − {a : a ∉ Pg}) ∪ {b}
        = (Qg − {a}) ∪ {a : a ∈ Pg} ∪ {b}
        = alt_group_units(Qg, alts) ∪ {a : a ∈ Pg}
        = Pg ∪ {a : a ∈ Pg}
        = Pg
    ```
    (since `{a : a ∈ Pg} ⊆ Pg`). Every unit in `Qg'` equals `Pg` with
    multiplicity 1.
  - **Mixed group** (some alternates taken, some not, or some `b ∉ Pg`,
    or another unit differs): neither `sum(Qg) = sum(Pg)` nor
    `alt_sum(Qg) = sum(Pg)` holds, so the group is in `G` and its unit
    lists are opened for step 1a.
- Because every group outside `G` has `Qg' = Pg` (the same units, with
  the same multiplicities, in both images; §3 counts a unit once per
  group for this reason), leaving those groups out removes the same
  multiset `X` from `P(k)` and from `Q(k)`, and `(P − X) − (Q − X) = P − Q`:
  `R(k)` and `A(k)` do not change, and they are all that steps 2 and 3
  look at. Step 3's mark is read only on units of groups in `G` (its
  statement says so), so it does not depend on the restriction either. A
  derived group that holds a one-sided unit differs (its digest hashes
  the unit's key and digest) and is in `G`: it is opened as any group
  that differs is (WP-155).
- Step 4 looks at `R(k)` and `A(k)` of `D` and of `V`, which do not
  change either. The group shortcut cannot skip such a key: step 2 has a
  finding for it, so a declared or `tu` group holding it has `Qg' ≠ Pg`,
  hence is in `G`; and since the other image's `V` has a unit of it that
  this image's has not, a derived group holding that unit differs too
  and is in `G`. The derived groups of `G` are opened (their unit lists
  given) for this as for step 3: to tell `removed` from `changed`.

The second point is why §4 is stated on differences. A rule that asked
"does the post-image have the key at all" would give a different answer
inside `G` for a key that also has a unit outside it. An entity whose first
declaration moved from one file to another is in two groups of `G`, once on
each side, and compares equal.

Step 2 needs the unit lists of the groups of `G` from both images. §5 says
how the verify job obtains them.

### 4.2 Preconditions

Groups whose units are compared (§4.1 step 2, or all groups) are checked
first, and inputs that break a precondition are rejected, never compared.
Per image, the pre-image first:

1. No `(class, file)` is given twice (`DuplicateGroup`).
2. Then for each group in the order given:
   - its unit list is present (`MissingUnits`);
   - the units are strictly ascending by `(key, digest)` (`digest.md` §11)
     (`UnitsNotAscending`; this covers duplicates, and two units of one key
     and digest that differ only in flags);
   - every unit's `flags` has no bit above bit 4, and bit 4 only on an
     indeterminate unit of the `tu` group (`BadFlags`);
   - `count` is the number of units (`CountMismatch`);
   - `indeterminate` is the number of units with the flag
     (`IndeterminateMismatch`);
   - `digest` is `group_digest(units)` (`DigestMismatch`).

Groups need not be given in order. A group with an empty unit list
(count 0) is accepted. Each error names the group's `(class, file)` and
the image it came from. These checks are why a group's sums are checked
against its units wherever there is a unit list (§8 "Sums are believed").

### 4.3 Interface

`slip_verify` (§3, §4, §4.1, §6), re-exported at the crate root from
`slip_verify::compare`:

```rust
pub struct Exemptions { /* changed, created, removed: Vec<Digest> */ }
impl Exemptions {
    pub fn none() -> Exemptions;
    pub fn new(changed: Vec<Digest>, created: Vec<Digest>, removed: Vec<Digest>)
        -> Result<Exemptions, String>;          // Err: a list not strictly ascending
    pub fn changed(&self) -> &[Digest]; // and created(), removed()
}

pub fn comparable(pre: &Digests, post: &Digests) -> Result<(), String>;   // §3

pub enum AtSums { Equal, Differing(Vec<(GroupClass, Vec<u8>)>) }
pub fn at_sums(pre: &Digests, post: &Digests) -> AtSums;                    // §4.1

pub struct Comparison { pub findings: Vec<Finding>, pub only_pre: u64, pub only_post: u64,
                        pub one_sided_derived: Vec<OneSidedDerived>,
                        pub used: Vec<Digest>, pub notes: Vec<Digest> }   // notes: §4.4
                        // only_pre, only_post, one_sided_derived: the unmarked one-sided keys of step 3 (sorted by (side, file, key))
pub enum CompareError {   // every variant: { class: GroupClass, file: Vec<u8>, post: bool }
    MissingUnits, UnitsNotAscending, BadFlags, CountMismatch, IndeterminateMismatch,
    DigestMismatch, DuplicateGroup,
}
pub fn compare_groups(pre: &[&Group], post: &[&Group], exemptions: &Exemptions)
    -> Result<Comparison, CompareError>;                                   // §4, §4.2 (no alternates)
pub fn compare_groups_with_alternates(
    pre: &[&Group],
    post: &[&Group],
    alternates: &[Alternate],
    exemptions: &Exemptions,
) -> Result<Comparison, CompareError>;                                     // §4 (with step 1a), §4.2
pub fn apply_step1a(p_units: &[Unit], q_units: &[Unit], alts: &[Alternate]) -> Vec<Unit>; // §4 step 1a on one group
pub fn taken_alternates<'a>(pre: &Digests, post: &'a Digests) -> Vec<&'a Alternate>;      // alternates step 1a acts on

pub fn names_changed(pre: &[NamesEntry], post: &[NamesEntry]) -> Vec<Digest>;      // §4.4
pub fn verdict(comparison: Comparison, pre_shard: Digest, rules: Digest, limit: usize) -> Verdict;
pub fn verified(pre_shard: Digest, rules: Digest) -> Verdict;
pub fn unverifiable(reason: &str, pre_shard: Digest, rules: Digest) -> Verdict;
```

and `compare::REASON_MAX` (4096) and `compare::NO_REASON` (§6).
`CompareError` implements `Display` and `Error`; `post` says which image
the group came from. `compare_groups` walks keys in order over the
occurrences sorted by `(key, digest)`, so the work is linear after
sorting; `R(k)` and `A(k)` are computed by merging the key's two runs,
which are sorted by digest.

The verify job (§5) uses them as: `comparable`; then `at_sums`; `Equal` is
`verified(…)`; `Differing(G)` is `verdict(compare_groups(groups of G from
each image, …), …)`. Every finding therefore has a key.

### 4.4 Notes: name-derived strings that changed

A unit's names digest (`digest.md` §9 "The names digest") is of the bytes
of the name-derived strings it passes on, which its digest holds only
symbolically. The map shard and the verify shard carry one per key
(`model.md` §8.7, section `names`). For every key with an entry in both
the pre shard and the post-image whose names digests differ, the
comparison has a **note** `names_changed`: `names_changed(pre, post)`, a
merge of the two lists by key, in key order. A key with an entry on one
side only gives no note: the key was added or removed, or its unit's
digest differs (a string cannot appear in a unit whose digest is equal),
and the findings say so.

Notes are not findings. They do not enter `total`, `findings`, `used`,
the counters of §7.2 or the verdict's kind: `verdict` ignores
`Comparison.notes`, and no exemption applies to one. The verify job
computes them from the whole lists before step 3 (so a verdict made at
the sums has them too), sets `Comparison.notes` where it compares, and
writes them to the post shard's `names` section, with the post-image's
file and name of the key, only when the verdict is `verified` or
`mismatch` (an `unverifiable` shard has none). A pre shard with `digests`
and without `names` is refused by the shard's decoder (`model.md` §8.7
row 1): a shard of another build is not "no note". Under the run's `--strict-names` (§7.1) each note is a finding of kind
`names_changed`.

**Stringised macro-argument notes (`strings_changed`, WP-188).** Each pair
accepted by step 2r (§4) with `Accepted.strings > 0` (recorded in shard
section 58, `model.md` §8.11) is a **note** `strings_changed` (`key`, `file`,
`name`, `count = Accepted.strings`), folded across `verified` and `mismatch`
shards under the fold checks of §9.3 (an `OVLY` v2 overlay with spans; since
WP-285 with or without a namespace rule). For a claim kind 1 (spelled obligation) mark in step 2r,
the claim holds in an observer iff it holds in **both** parses of that same
observer: *post*, the obligation is in this parse's `held` (§10.2); *pre*, the
step-4 parse has at least one resolved written reference whose whole written
range (qualifier, leading `::` or unqualified destructor `~` included) is
**exact**ly the markable edit's non-empty pre range, no unresolved/dependent
name answering that range, and every such reference's origin has the
obligation's non-colliding pre-image key `K` (computed under an empty rule
table and `ReadOnly::EVERY_FILE`; because no rules apply in the pre-image key
space, ownership has no effect there). When the range is a body range (tier
2, §10.2 rule 2; WP-369), the references answering it must also come from
**every expansion** of its definition in that parse (Kiln's
`PpRecord::expansions_of`), each through Kiln's `Origin::Body` of an
expansion of that definition: an expansion whose copy of the name is not a
resolved reference with `K` (it is stringised only, or names another entity)
keeps the claim from holding. **If §10.2 rule 6 decides the claim, that
answer replaces both sides:** the claim holds iff the rule says *holds*, and
neither `held` nor the pre check is asked. The rule has read both parses.
One text in a `#define` can then stand in the literals for a different
overload at each expansion, if each selects what it selected before.
Under a namespace rule the exact-range check is
one-sided: *pre* requires an exact single-name range, while *post* uses
§10.2's `held` (any answering reference ending at `hi`), so extra tokens before
the name in the post range are caught on the substituted copy by `stream'`
equality, and a qualifier is the rule's mapping. **Without a namespace rule**
(WP-285) both sides also need the range to be exactly one name: every name
Kiln records that answers it (§10.2 rule 1: it ends at `hi` and starts at or
after `lo`) starts at `lo`, and at least one does
(`slip_digest::spelling::exact_name_claims`, on each side's range). So no
token beside the name (a qualifier, an elaborated-type keyword such as
`struct`) is inside a mark, and a hand-built edit set cannot add one to or
drop one from the literal. A **qualified reference** (`::f`, `n::f`) inside
a stringized argument is not widened here: the pre claim still needs its
whole written range, and a rename edits the name alone, so its literal
stays strict and the holder is `changed` (fail closed). That refusal is
counted apart: the job counts the pre-image's string sites a mark of such a
claim reaches (`slip_digest::spelling::qualified_name_claims`: the claim's
pre range is exactly the name of a resolved reference whose whole written
range starts before it, and the claim does not hold) as
`verify.strings.qualified_name` (§7.2), and a not accepted observer with it
has the reason `string_qualified_name` (§7.4). Under `--strict-strings` (§7.1) each such pair is a
finding of kind `strings_changed`, ranked with `names_changed`. Without a
namespace rule the observer is accepted by outcome at best, never strict
(§7.4 `strings_changed`).

**Dependent calls (WP-526).** Patterns and instantiations both require
the stringization and edited-argument proof in `digest.md` §9. A dependent
call can have no array-to-pointer decay in the pattern's stream. In
that case Kiln must prove the whole literal's aggregate use `Deferred`
in an exact, nonempty enumeration of direct holders in that command.
A single `Unknown` or `LengthObserved` holder prevents this proof.
The pre and post images must agree on the use proof, including whether
a concrete decay was observed. Neither image borrows a conversion,
a holder, or a claim from the other. The comparison still checks every
other byte and every specialization's own stream.

The absence of an instantiation is never treated as evidence of a decay.
An accepted pair records each changed string site its pattern defers in
`changed`, with the `string` bit and `rows` 1 when an instantiation in
this command decays the literal, else 0 (`model.md` §8.11). A site with
no such row in the whole run is residue `pattern_unwitnessed`, as a set
site is (§9.3): listed; under the closed-world premise (§1.1) it is
accepted by outcome, not strict; without the premise `slip verify` still
prints `verified` beside the list. A literal that the pattern's own stream
decays needs no instantiation and is not recorded there.

When the literal has no array-to-pointer conversion in its own stream, a
use that Kiln answers `Unknown` keeps it strict, so the edit is refused. A
literal with that conversion is accepted without asking Kiln, also where
Kiln would answer `Unknown`. It stays strict in the condition of a
`static_assert`, in a template argument and in a `decltype` operand. An
argument of `__builtin_object_size` is a use that Kiln answers `Unknown`,
and at run time the program's value changes.

Many of these refusals are lost moves, not wrong images: every use decays
the literal, and Kiln does not prove it. Known at this pin:

- any use inside a lambda with an instantiation; a range `for`; a
  `constexpr` function; a pack expansion; the initializer of a `static`
  local variable, and what else Kiln's rule R1 excludes; an explicitly
  specialized or befriended callee;
- refused in the pattern alone, with the instantiation accepted: a call of
  a function template of a namespace; a call of a non-static member
  function through a dependent object (`T().rep(#x, x)`) or through `this`;
  insertion into a stream-like class (`o << #x`); a literal that is an arm
  of `?:`; a parameter of class type that is built from `const char *`.

The list is not complete. Kiln's rules D1 to D3 and R1 to R3 say which uses
of an instantiation it proves, and its rule for `Deferred` which uses of a
pattern (`spec/ast.md` there). A default argument, a `requires` clause and a
`noexcept` operand are no function body and have no holder at all.

**Trusted base for every consumer** (WP-285). The string arm of step 2r, the
claim checks above (`check_pre_string_claims`, `exact_name_claims` and the
spelling check's `held`) and `slip_digest::relax_str` (conditions 1 to 5)
are trusted for `slip rename`, `slip check` and every transform, not only
under a namespace rule. Kiln's `Origin::Made { Stringize }` and `Origin::Arg`
records, `PpRecord::made`, the regrouped flag, the spelling locations of the
argument's tokens and of the literal's pieces, `PpRecord::expansions_of` and
the written-reference rows are trusted inputs for every consumer: Slip
decides no stringization itself and lexes nothing. The jobs of a run whose
overlay has a markable span parse with `written` and `pp_record` on, on both
sides. G-pat and G-dep stay behind the namespace rule: without one no set site
is recorded, step 2r accepts none, and the fold refuses a shard with one
(§9.3).

### 4.5 Declared sites in entities and specialisations (Rule S)

Rule S applies only to site-scoped changes (§2.2). A direct
`changed` finding must have the very key named by the edit-set entry.
The two entity trees are compared with holes at that key's own sites.
This requires neither a pattern nor an instance. A separately recorded
definition is compared flat when the entity tree is holed. A derived
`derived_changed` finding instead requires the specialised definition
below (WP-291). Both paths use the same exact-node check, flat sides,
`edit_verdict`, place checks and one-sided guard. Both retain their
findings and can be accepted only by outcome.

The hole covers the declared expression, including names selected inside
it. Its boundary still compares type and value category. Implicit
conversions of the result, the callee of an enclosing call and the
reader of a compile-time value stay outside. Changing a constexpr
function can therefore be accepted while a changed array bound or
template argument read from it remains a finding. Two disjoint sites in one function have separate holes. The interval between them is compared. A failed comparison
can list changed reference targets from the existing traces of the
whole unit. Those names are diagnostic and do not select the holes.

**The sites** (WP-478). Read the edit set named by `Overlay.edits`
through the checked decoder and verify its content id. Each in-force
`changed` entry whose key the job declares changed supplies a candidate
place (`Exempt.place`, `edits.md` §6.2). Collect equal places together,
retaining all of their declared keys. The reader rejects an empty
range. Without an overlay, with a missing, malformed or mismatched
edit set, with a nonempty rule table or with any declared changed key
lacking an in-force entry, the entire job has no sites.

The atomic groups are the replacement groups and the replacement
members of mixed groups (`edits.md` §5.5). An ungrouped replacement is
a singleton. For an indivisible run the edit set lists no groups.
Treat all its replacements as one group only if both group lists
are empty and the checked transform request named by `EditSet.transform`
matches its content id and records indivisibility. A missing or bad
request leaves the singletons in force. The reported group count
carries no authority.

**The own write.** Judge all candidates together for the declared
changes and image. A worker reuses the result for observers with
the same inputs. A child is a maximal candidate strictly inside its
parent. Work from the children outwards. For a place P, call the
replacements wholly inside P (including one exactly equal to P)
`All(P)`. The following tests determine validity and the own write
`W(P)`.

1. The file and its pre-image content and size must match the overlay.
   Places that overlap without containment are both invalid. Every
   replacement intersecting P must contain P or lie inside it. No
   insertion may lie strictly inside P. An insertion at either end
   stays outside the hole and is compared.
2. An empty `All(P)` invalidates P. If all these replacements belong
   to one group, they are `W(P)`.
3. Otherwise form `Rest(P)` by removing from `All(P)` the accounted
   replacements `Acc(Q)` of each valid child Q for which
   `owners(P) ⊆ owners(Q)`. Every key using P's hole must itself
   declare Q. One common key would let a second holder of the same
   source use a declaration made only for the first. Applying the
   subset test at every level prevents switching keys across a deeper
   nest. A child with extra owners can still account for its write.
   A genuinely different holder with disjoint keys cannot. No relation
   between owners is inferred from declaration extents.
4. Let e be the replacement of exactly P's range, if present in
   `Rest(P)`. When e is the entire remainder it is `W(P)`. Otherwise
   the remainder excluding e must be nonempty and have exactly one
   group. It is `W(P)`, together with e if e belongs to that group.
   A foreign e carries P and stays in the parent's remainder. A valid
   P accounts for all of `All(P)` except this foreign e. No edits of
   an invalid P are subtracted from its parent's remainder.

A place is **carried** if a replacement strictly contains it or a
foreign e carries it. A copy can move or repeat the edited text.
Its old slot does not locate it after the edit. A carried place
therefore has only a pre-image location. Every other place must map
through the overlay's spans to a nonempty post-image, with an applied
span inside and none straddling an end. Failure invalidates that
place. The pre-image span for minimality is the hull of `W(P)` alone.
No strictly smaller written node inside P may cover this span. Nested
writes removed in step 3 and foreign carriers cannot stretch the span
and conceal a changed binding beside the write. The post-image span
is the whole mapped place.

**Which sites become holes.** In each tree independently, take the
valid places in its file and root bounds. Keep only the maximal ones
before restricting a direct holder to its own declarations. If any
maximal place is carried, refuse that side with `carried_place`.
An enclosing tree may therefore have one outer hole while another
tree holding only the moved inner site keeps its finding. A stationary
inner site can be a hole in a tree holding it alone. Both images must
agree on the maximal sites used. Exact node, minimality, alignment,
place checks and report rows apply to those holes. A nested site
inside a hole needs no second location in that tree.

**Refusal scope.** An invalid place supplies no site in any tree.
An observer that read its file in either image cannot be accepted.
Check both shards' input lists before accepting equal sums or granting
a waiver. An included expression can belong to the enclosing function's
digest group and have no group of its own. Missing inputs cannot prove
that the file was absent. A comparison that would otherwise pass becomes
unverifiable with reason `unmappable_place`. Concrete refusals keep
their findings. A file absent from both complete input lists does not
block that observer. The run-wide failures
above apply the same refusal to every observer of a site-scoped
declaration.

**The rule for specialisations.** A determinate `derived_changed` finding on key D is
accepted by Rule S when all five hold:

1. D is the `definition` unit of an entity instantiated from a pattern
   (a specialisation), and its definition tree holds the same declared
   sites on both images (each by its exact written extent, in the
   tree's file and bounds).
2. Each site is one written node of the definition tree, of exactly
   the site's extent (never a list run, never a narrower range: `locate`
   tie rules, `digest.md` §15.5), on both images. On the pre-image the
   node must be minimal for the atomic write as above. The post-image
   node must match the mapped place exactly.
3. `slip_digest::tree::edit_verdict` of D's entity tree (compared
   whole, no hole) with its definition tree holed at the sites is
   `Aligned` on the flat sides of the same walk: no indeterminate unit,
   the derived units under it equal, nothing differs outside the holes.
4. **The place** (`08` §9.2 "The place"). On each image some expression
   has the site's exact written extent. No such expression, expression
   inside the site or enclosing expression up to the full-expression is
   instantiation-dependent. The innermost lambda body containing the site
   bounds that search. No generic lambda body holds the site.
   If Kiln records a written token pair without a single-file expression
   range, refuse with `no_node` unless translation-unit order excludes
   the site from that pair. An implicit node with no written tokens
   supplies no such pair.

   For each direct holder and each instantiated definition `e`, require
   **`pack_free(e)`** on each image. Kiln marks a pack by the pack flag
   of a template parameter or by a declared type that is a pack expansion.
   Compute the following set of holders once per image. Positions, extents
   and include chains play no part in this computation.

   The owners of a declaration `d` are Kiln's `text_owner(d)` if distinct
   from `d`, its `closure_owner(d)` if present and its `lexical_ctx(d)`
   if present. Start the traversal from three sets.

   - **Names.** For every written reference whose entity is a pack,
     start at its stored `enclosing` declaration.
   - **Declarations.** Start at every pack declaration other than a
     template parameter.
   - **Heads.** Inspect the parameter lists attached to `d` through
     `template_info(described_template(d))` and `partial_spec_info(d)`,
     including parameter lists nested in template template parameters.
     If any declares a pack, start at the owners of `d`. Merely declaring
     a pack in the pattern's own head leaves the pattern eligible.
     Naming it there makes the pattern a holder.

   Visit each reached declaration once, add its first declaration to
   the set and continue through all its owners. Distinct redeclarations
   have their own edges. The image is **unplaced** if a pack reference
   lacks an enclosing declaration, a walk reaches a template parameter
   or any visited declaration below the translation unit has no owner.
   Then every key checked on this image fails the pack condition.
   Otherwise `pack_free(e)` holds exactly when the first declaration of
   `pattern_origin(e)` is absent from the set.

   Failure on either side gives the single refusal reason `pack`, even
   for an unaligned comparison. Only an aligned comparison can receive
   the `consequence` label. The `verify.sites.pack_unplaced` counter
   counts each paired key affected by an unplaced image once, even when
   both images are unplaced.

   An expansion or fold names an unexpanded pack. Counting and indexing
   write its name. A pack capture names or declares a pack, and an
   implicit capture needs a use in the body. A declaration repeated by
   substitution is a pack or appears in a pattern that names one.
   Thus, without these operations, substitution cannot multiply a node
   through a pack or give several pack elements one written place.
   The same ownership test applies to a direct entity tree. For example,
   a variadic lambda beside a declared call in a plain function makes
   the function a holder and refuses the site. An uninstantiated pattern
   can pass when a pack query or fold beside the site does not put the
   direct entity in the holder set. The occurrence of a query or fold
   in the written tree alone is not a refusal. The site must still be
   listed by outcome, and an undeclared change beside it still fails
   the holed comparison.

   This argument relies on five facts about Kiln.

   - **K1.** In a clean unit without unrecorded references, every
     resolved written name has a row with its entity.
   - **K2.** Every pack satisfies the pack test above.
   - **K3.** The recorded enclosing declaration holds the written name,
     including names in template heads. A missing holder fails closed.
   - **K4.** From a non-template-parameter declaration written in a
     function or class the owner edges reach that function or class,
     or the walk encounters an unplaced case. A lambda in a template
     parameter's default argument can lead to that parameter, where
     Kiln records no edge back to its template.
   - **K5.** A template parameter list written inside a function or
     class is reachable through the head records or a nested parameter
     list described above.

   | Written form | Pack condition |
   |---|---|
   | Pack only declared in the pattern's own head | passes |
   | Pack named in that head, including a constraint, default or parameter type | fails |
   | Pack named in a leading return type or declaration specifiers | fails |
   | Out-of-line member naming the enclosing class pack in its qualifier | fails |
   | Pack named only in an earlier declaration's default argument | fails |
   | A pack in a lambda whose owner walk reaches a template parameter | fails for the entire image |
   | In-class member with the pack confined to its enclosing class head, including a partial specialisation | passes |
   | Plain member beside a variadic member, friend template or default member initializer holding a variadic lambda | passes |
   | Pack-free generic reduction or a pack-free included fragment in an otherwise eligible variadic template | passes |

5. **A specialisation on both sides** (`08` §9.2 "A specialisation on
   one side only"): D is such a unit on both images, and the observer
   has no derived key on one side only (`verify.derived.only_pre` and
   `verify.derived.only_post` are 0). Step 3 reports such a key only
   when it is emitted, and an edit that makes the observer instantiate
   a specialisation it did not (the site's new content naming
   `twice<long>`, say), or stop instantiating one, changes what the
   program is made of; no hole excuses it, so while one exists the rule
   accepts nothing in the observer (`one_sided_specialisation`).

Direct holders do not consume the specialisation budget and remain
eligible after it is exhausted. At most 256 specialisations are accepted
per observer (`08` §9.2 "A budget per site"); past it, `budget`. Anything
else keeps the finding. The pre-image's answer comes from step
4's parse; the post-image's from a parse of its own through the same
entries as step 1's, whose inputs must equal step 1's (G3); a parse
that differs gives no post answer and the rule accepts nothing. A
specialisation's local declarations are numbered through the offset
map, so a post-image local's place is the pre-image's (`08` §9.2 rule 4).

**Why by outcome.** Inside a hole nothing is claimed: the site's new
expression means something else in each specialisation by design, and
no comparison says what. What the rule proves is that everything
outside the site is unchanged, in every specialisation it accepts, and
that the site's place is not one where instantiation could reach into
the hole. The build and the tests judge what the hole does; the
observer is never strict.

**The report member.** The accepted findings are waived in the
observer's section 49 (`ByOutcome`) under the cause `declared_site`,
one entry per maximal site with its place as the kind (`<path>:<line>:<column>`
of the pre-image, 1-based, by bytes) and the keys it accepted; the
direct holders and patterns are its `templates` (by display name). The run's text (§7.1,
`slip verify`) prints them as `waived declared_site
<path>:<line>:<column> <keys>` and `template <keys> <name>` under the
observer's `verified_by_outcome` line, and §7.4 lists the observer with
the reason `declared_site { n }` (the JSON report of `verify`, `check`
and `rename`).
The counters are `verify.sites.accepted` and
`verify.sites.refused.<reason>` (§7.2). The tier of §4 step 5 runs over
the other findings: an observer with another finding the tier refuses
stays `not_accepted`.

**What a reader must trust** (the trusted-base addition of Rule S).
The error guard assumes Kiln’s contract that in a complete unit with
zero error diagnostics no error-marked expression or error type is
reachable from a root the client digests (Kiln WP-5476). Kiln’s
`Ast::reachable_exprs()` covers the roots specified in Kiln
`spec/ast.md` §5.1, including declarations created in failed trials.
Any reachable `RecoveryExpr` or expression carrying `ExprDeps::ERROR`
still makes every tree indeterminate, even without a diagnostic.
An orphan in the append-only expression arena supplies no evidence
about those trees. The invalid-declaration guard is unchanged.

The declaration producer and the checked DECL tag preserve the form
of the declaration. The comparison keeps site keys out of
`Exemptions::list_for` and the judge binds each direct tree to its
own in-force entries. The overlay binds the set by content id.
`slip_digest::tree::site` (`site_sides`, `site_place`, `site_verdict`),
which builds both images' trees with the comparison's walk (no rule) and
compares them through `edit_verdict`; Kiln's written extents of
instantiated nodes (`ExprExtents`, `StmtExtents`: a node of an
instantiated body has the written extent of the pattern node it was
made from, rebuilt or shared; Kiln `spec/ast.md` §21.2, pinned by
`slip_kiln`'s `rule_s_rebuilt_lambda_body_keeps_the_pattern_written_extent`),
Kiln's `is_instantiation_dependent` bit and its lambda records
(`LambdaData::body` and `call_op`). For the pack check the reader trusts
Kiln's declaration and written-reference tables under three assumptions.
On a clean parse with no unrecorded references, every resolved written
name has a row naming its entity (K1). The two facts in condition 4
identify every pack (K2). Every written declaration, even an unnamed
pack, has a position (K3). The position mapping trusts Kiln's
expansion locations and inclusion ranges (`spec/source.md`,
“Inclusions”). Only the buffer's own range can terminate an inclusion
chain without an entering directive.
Slip pairs no instance node with a pattern node: each tree is searched
by extent on its own. The edit set's places and the overlay's spans are
read through `slip_model`'s checked decoders. The judge trusts the edit
set's atomic grouping. `Exempt` does not identify individual edits.
The checked request's indivisibility flag, the child and owner
tests, grouping, insertion and carrier checks and own-write hull
(`verify_sites::places`), the mapping of a place to the post-image
(`verify_sites::map_place`), selection of maximal sites
(`tree::site::held_sites`), the file test on both digest group lists
(`Sites::unmappable`) and the fold into the tier
(`verify_sites::decide`, `tier_with_sites`) are trusted with the job.

## 5. The verify job

One job per observer and round, run by a worker (`spec/exec.md` §5, §8.4),
given the observer, the round, the **image** (§5.1), `Declared`, and two
numbers: `limit`, the findings a verdict keeps (default 64), and `locate`,
the findings that are named and localised (default 16; §6.1). The image,
the `Declared` and the round of the pre shard travel in the job
(`Job.post`, `spec/exec.md` §5.2).

### 5.1 The post-image

A post-image has one of two forms. The **tree form** (M1) is a set of
directory trees beside the subject; it is specified first, and what it
says about roots, the post command and guards G1 and L1 is about that form only.
The **overlay form** (M2; the overlay of
[02](../docs/design/02-pipeline.md), which needs Kiln's request KF2) is
specified at the end of this section. The steps of §5.2 are the same for
both.

```
Image   := list<RootMap>              sorted by `subject`
RootMap := subject: path, post: path
```

- Each `subject` and each `post` is the real path of an existing directory
  other than `/`, spelled as on disk (`slip_spelling::real_path`:
  `canonicalize`, then the walk of `spec/edits.md` §2.1, "One
  spelling"). `--root` and `--post` are given that spelling, so a root
  given in another case or normalisation verifies, and the report names
  it as the disk does; a root of a job's image (or of an image written
  by hand) that is not its own spelled real path is refused
  (`image: <root> is not the real path of a directory`). A file's
  identity under a root (below) is taken through the same function. No root of an image, subject or post, equals another
  root of it or lies under one (`/a/b` lies under `/a`; `/a/bc` does not),
  except that a post root may lie under a subject root (its own or
  another's). Every root is UTF-8, since it becomes part of a command line
  Kiln reads, and no `post` contains `=` (the post command below). An
  image that breaks one of these is refused before any job runs
  (`spec/exec.md` §8.7).
- An image with no root map is the **identity**: the post-image is the
  subject as it is on disk now.
- **Under a root** is decided by file identity, never by spelling. A
  directory is under a root when it, or one of its ancestors, is the
  root's directory, compared by device and inode; the nearest such
  ancestor decides, so a directory under a post root that lies under a
  subject root is under the post root and not under the subject. A file
  is under a root when its directory is: a file's own inode is never
  compared (a post tree made of hard links to the subject's files is
  legitimate). A path is resolved as the kernel resolves it, component
  by component, symbolic links followed; it stops at the first component
  that does not exist, since what does not exist cannot change where the
  path leads. A root whose identity cannot be read is compared as bytes.
- The file whose real path is `s/x`, for a subject root `s` with post root
  `p`, is in the post-image the file `p/x`. A post root holds the whole
  tree: a file that is not in it is a file the edit deleted. A file under
  no subject root is the same file in both images.
- The **subject path** (`digest.md` §11) of a real path `p/x` is `s/x`; of
  any other real path, the path itself.
- **A rebuilt file** (`spec/edits.md` §2.1) is a file of the image
  like any other. Under a subject root, the post tree holds what the
  build regenerated. In a build directory beside the subject, that
  directory is given as a root of its own (`--root <build> --post
  <regenerated build>`): the command's `directory` and its words under
  it are rewritten as any root's are. Under no root it is the same
  file in both images, so the image cannot hold a regenerated one: it
  is **frozen**, and guard RB (§5.3) refuses an observer in which it
  still declares what a rule says was left. Slip
  runs no generator: the post tree's rebuilt files are the user's
  build's.

**The post command** is the observer's `Command` (`spec/model.md` §7)
with `argv[0]` and `env` kept and:

- **Path-bearing words** resolved. A path-bearing word is an input (a
  word that does not start with `-` or `@` and is no option's value), or
  the path in the value of `-I`, `-iquote`, `-isystem`, `-idirafter`,
  `-cxx-isystem`, `-include`, `-include-pch`, `-isysroot`, `-F`, `-B`
  (joined or separate), `--sysroot` and `-resource-dir` (separate or after
  `=`), `--embed-dir=` and `--gcc-toolchain=`. The value of any other
  option (`-D`, `-o`, `-x`, `-Xclang` and the rest of Kiln's options that
  take a separate value) is not one. The path's **leading parts** are
  resolved against `directory` (against `/` for an absolute path), by
  real path, shortest first: for a relative path the empty one (the
  directory itself) first, then each one that ends at a component. The
  first that is in the subject, by identity (a directory under a subject
  root; for the whole path, a file whose directory is), is the part that
  **reaches the subject**, whatever its spelling (`../s` from a
  directory outside every root, another letter case on a file system that
  ignores case, a symbolic link to the subject). It is replaced by the
  same place in the post tree: written relative to the post command's
  `directory` (by its real path) when the path is relative, absolute when
  it is absolute. **The rest of the path is kept byte for byte**: `../s/./inc`
  becomes `../p/./inc`, so two words that reach one directory by two
  spellings stay two spellings. A path that is unchanged by this is kept
  as written. When the rest has a `..` component, the path is instead
  resolved whole to where it ends (in the post tree when that is in the
  subject) and written whole, relative for a relative path (kept as
  written, through the subject, when it followed a symbolic link there).
  Each path so rewritten gives one **map pair** `(post prefix, prefix as
  written)`: the new leading part and the one it replaced, each followed
  by `/` (both bare for a file named whole; an empty leading part stays
  empty); a path kept as written gives the identity pair of the path.
- `directory` resolved the same way (an absolute path; it gives no pair).
- In every other word, and in a path-bearing word that does not reach
  the subject, the **textual rule**: each occurrence of a subject root
  that is followed by `/` or by the end of the word replaced by its post
  root. Occurrences are taken from the left and do not overlap; no two
  roots match at one place, since no subject root lies under another.
- Then, after the last word, one word `-fmacro-prefix-map=<post
  prefix>=<prefix as written>` per map pair other than the identity, each
  once, with the pair `(<post>/, <subject>/)` of every root map among
  them, longest post prefix first (descending bytes, the order Kiln
  applies them in, below).

With the identity image the post command is the observer's command.

**Spellings.** The added words make the spelling of every file the
post-image parse reads the spelling that file has once the edit is
applied to the subject, which is the program the claim of §1 is about;
without them a constant computed from such a path (`sizeof(__FILE__)`)
would differ for every file of the tree. Kiln keeps the entries of
`-fmacro-prefix-map=` and `-ffile-prefix-map=`, the command's own and
the added ones together, sorted by their old prefix in descending byte
order (a stable sort), and replaces the old prefix of the first that is a
plain string prefix of the path (`kiln_source/src/manager.rs:691`,
`set_macro_prefix_map`; `:703`, `remap_macro_path`): of two entries that
both match, the longer. Every spelling of a file reaches the program
through that function: `__FILE__`, `__BASE_FILE__` (the main file's) and
`__FILE_NAME__` (its last component, after the map;
`kiln_pp/src/expand.rs:1300`), `__builtin_FILE()` and
`std::source_location::current().file_name()`
(`kiln_sema/src/builtins.rs:3619`, `:3741`), and a contract's location
(`kiln_sema/src/contracts.rs:219`). The name of a `#line` directive also
goes through it, though it is the source's text and not a path of
Slip's: G5 below.

The invariant the pairs keep, which G5 (§5.3) checks and refuses when it
cannot: **every spelling of a file the post parse can produce is mapped
to the spelling that file has when the post tree stands in the subject's
place.** A file's spelling is made from the path of the word that found
it (an include directory, the main file, `-include`) or from its
includer's spelling, so it begins with the post prefix of that route. Two
routes can reach one file (F6: `-I../s/inc` and the includer's directory
of an absolute main file); the file is then spelled through whichever
route loaded it first, in the post parse as in the real post-image, and
each route's own pair gives its real spelling, provided that no pair of
another route matches it first. That is what G5 checks: when one post
prefix is a prefix of another, the shorter one's pair applied to the
longer post prefix gives exactly the longer one's written prefix, so the
order in which Kiln tries them changes nothing. Keeping a relative word
relative is what makes this hold in the common case: `../p/` and `<p>/`
are not prefix-related. A word that reaches the subject through a
symbolic link or another letter case gets a post prefix another route
also has (`<p>/` for `-I/link/inc` with `link` a link to `s`, and for the
main file `s/a.cpp`) with another written prefix, and is refused.

A second invariant makes the first checkable: **every pair emitted has
its post prefix under a post root.** A prefix map rewrites every spelling
under its prefix, whatever route reached the file: another word kept as
written, an absolute `#include`, `-include`, `#embed`. Only a post root's
files are spelled through mapped words alone; a directory under no root
can be spelled by any of them. So a word spelled through the subject
whose path leaves it, by `..`, to a place under no root (`-I/s/../s2/inc`;
`-I../../ext` from a `directory` in the subject, when the post directory
is not as deep) gets no pair: the job is `unverifiable` under G5, naming
the word. This holds for every way a pair is made, since every
path-bearing word goes through the one rewrite: include directories
(`-I`, `-isystem`, `-iquote`, `-idirafter`), included files (`-include`,
`-imacros`), the main file, and a relative word resolved against the
directory. `directory` makes no pair: spelled through the subject and
leaving it, it is rewritten to where it ends. A relative word that names
the same place from the post directory is kept as written and makes no
pair either (the identity). A word that leaves one subject root into
another is rewritten into that root's post tree; its pair is then under a
post root, and it disagrees with that root's pair, so G5 refuses it by
the consistency check.

"Under a post root" is decided by real paths: a relative post prefix is
walked from the real path of the post command's directory, each component
resolved before the next, a `..` taken from a real path only; where a
component does not exist, the deepest existing ancestor decides, and only
when no `..` follows. Nothing is folded lexically.

The rewrite resolves a word by the subject's walk; the real post-image
walks the post tree in the subject's place. The two agree when every name
the walk looks up in a directory of the subject has the same kind in both
trees (directory and directory, file and file, missing and missing, links
with the same target). G5 checks this for the command's directory and for
every path-bearing word with a `..`: before the word's last `..` every
difference counts (the `..` of the real post-image is taken from where
the post tree's entry leads); after it, only a link in the subject (the
rewrite writes the place the subject's walk reached, its links resolved).
A `..` after a component that does not exist is not folded either: such a
word is kept and refused, since where it ends cannot be decided.

The textual rule rewrites what is not resolved: `-DROOT="/s/"` becomes
`-DROOT="/p/"`, and `-DROOT="/s"` is kept (the root is followed by `"`);
so is a subject root that happens to occur inside a longer path
(`/mnt/s/x` for the root `/s`), which then names nothing, or something
else. A word whose path the rewrite does not see (`-Wp,-I../s/inc`, an
option Slip does not list) is not resolved at all.

**Why a wrong `verified` cannot come of it.** What the tree form
establishes, for the parse of step 1, is: *the post-image parse neither
read a file nor looked for one in any directory under a subject root (and
not under a post root), "under" decided by identity; and every file
outside every root that both images read is the same bytes in both.*

**The claim.** A tree-form verdict compares the subject *as the map phase
read it* with the post tree *as it is at verification*, both against
everything outside the subject as it is at verification. The subject as
the map phase read it is the files the map shard's `inputs` name under
the subject roots, with the recorded sizes and digests, and nothing at
the places under those roots where the map parse looked and found
nothing. This is §1's `A`, "the subject as planned". The post parse saw
exactly what a parse of the subject with the edit applied, run with the
observer's own command, would see at verification: under the post roots
the post tree, which is that subject's tree, and elsewhere the file
system as it is. The pre side is the map shard. O2, N1 and N2 establish
that it is what a map parse of that subject would give against today's
outside: every file outside the subject that it read is unchanged, none
has appeared outside where it found none, every place where it found a
file leads to that file, and its inputs are one file exactly where they
were.

Every lookup a map parse would make is one of the map parse's: the same
command and the same files up to the first difference, which the guards
exclude. Each is a recorded place, found or missed, walked again:
- a quote name beside its includer (the includer's directory as the
  front end entered it, which is its first spelling and itself a place);
- `#include_next` and `__has_include`, in every form;
- `#embed` and `__has_embed`;
- a forced include;
- the main file (a file read).

The absolute names of "What remains outside" are the exception.

A lookup the post parse makes that the map parse did not is the edit's
effect, and the comparison judges it. For example, the edit spells a
file first through a link retargeted since, and a header beside it is
found where the link now leads: `verified` when it is equivalent
(`n2_first_spelling_moved_by_the_edit`).

**Whether the subject on disk is still the subject the map phase read
is not part of the verdict.** A subject edited in place after the map
phase, or given a header at a place where the map parse found none,
verifies against a post tree made from the subject as it was
(`n2_subject_edited_in_place_after_the_map_phase`,
`n2_subject_header_created_after_the_map_phase`). That question is
checked elsewhere:
- by R2, when step 4 parses the pre-image at a finding;
- by the identity image, which parses the subject on disk (both trees
  above are refused there);
- by `slip apply --write`, for the files it replaces, before it writes
  (`spec/edits.md` §7.3 step 1, `stale_file`);
- by the overlay form, which reads the subject on disk as its pre-image
  and so checks the sums of the subject's inputs and the subject's
  negatives on every run: O1, O2, the subject's sums, N1 and N2 of §5.2
  step 2 (`spec/landed/exec/WP-074.md` §5).

N2 (ii)'s comparison of identities at the recorded paths of subject
inputs is stricter than the claim needs: a subject changed in content is
not refused, but one changed in identity is
(`n2_two_subject_inputs_made_one_file`). It is kept because a post tree
is commonly made of hard links to the subject, so an identity change in
the subject is usually one in the post tree too, and the check costs
nothing.

And, by G6,And, by G6, the subject path of every file the post parse read
under a post root is a real path of the subject, or a created path under
real directories of it: the links the parse followed under a post root
are the subject's, by name and target, and none of the subject path's
existing components is a link. Ownership (§2.1), which is of real paths,
is therefore decided for a post file as for the subject file it stands
for (§5.1 defines the post file of `s/x` as `p/x`, which means that only
where both trees have the same links along the route). The post tree
stands in the subject's place only for what is inside it: a route that
leaves a post root (`#include "../ext/k.h"`, a link `inc -> ../ext`, a
header's `..`) reaches what is beside the post tree, which is not what is
beside the subject when the two trees are not beside each other. O2 does
not see it (the file read there need not be in the pre-image's inputs),
nor G1 or L1 (it is under no subject root). By G6 (iii), every such route
ends where the same route from the subject ends, by real path, for every
place the parse looked at, so that what the parse found and what it did
not find outside the post tree are what the subject's edited tree would
find. A word of the command that leaves by `..` is rewritten to the
subject's place (above) and does not leave. The cost: a post tree placed
elsewhere than beside the subject (at another depth, or under another
parent) whose files or links reach outside it by a relative step is
refused; put the post tree beside the subject (`s` and `post` in one
directory), or reach the outside tree by an absolute path. Each half is
one guard of §5.3:

| Guard | What it establishes | Pinned by (`crates/slip_cli/tests/`) |
|---|---|---|
| G1 | no file the parse read (`inputs`, real paths) is under a subject root, by identity | `verify_job.rs` `g1_*`, `f3_case_insensitive_spelling`; `image.rs` `s5_1_under_subject_by_identity` |
| L1 | no directory of the search list, no directory that would hold a place a lookup tried (found or not, `#include` and `__has_include` in every form, `#embed` and `__has_embed`, `-include`), and no directory of a file read, as spelled, has its resolution look a name up under a subject root | `verify_job.rs` `l1_*`, `f3_symbolic_link_to_the_subject`; `crates/slip_kiln/tests/lookups.rs` for what the log holds |
| G6 | the subject path of every file the post parse read under a post root is a real path of the subject or a created path under real directories of it (the links along the routes are the subject's); and every place the parse looked at by a route that leaves a post root is the place the same route reaches from the subject | `verify_job.rs` `g6_*`; `verify.rs` `g6_link_in_subject_directory_in_post_end_to_end`, `g6_route_leaving_the_root_end_to_end` |
| G4 | no word is a response file, whose words Kiln's driver would read without Slip seeing them | `verify_job.rs` `g4_response_file` |
| G5 | every spelling of a file the post parse makes is mapped to its spelling in the real post-image: every pair's post prefix is under a post root, the map pairs are consistent, no prefix map of the command's own overlaps them, no `#line` name is mapped | `verify_job.rs` `f6_two_routes_to_one_file`, `f6s_two_routes_through_a_link`, `f6r_two_routes_no_edit`, `g5_command_prefix_map`, `g5_line_name`, `z1_word_leaves_the_subject`, `z2_word_leaves_the_subject_absolute_include`, `z_control_word_stays_in_the_subject`, `z_word_leaves_into_another_root`, `a3_post_directory_becomes_a_link`, `a3_link_deeper_in_the_word`; `image.rs` `s5_1_post_command_resolves`, `g5_command_prefix_maps`, `g5_word_leaves_the_subject`, `g5_missing_prefix_under_a_post_root` |
| O2 | every file outside every root that both images read has the pre shard's size and digest; and every file the map parse read, under no subject root, that the post parse did not read is still a regular file at its own real path, of that size and digest (an image other than the identity) | `verify_job.rs` `o2_outside_drift_at_the_sums`, `o2_found_outside_header_deleted*`, `o2_has_include_true_then_deleted*`, `o2_unread_*`, `o2_merged_inputs_pair`, `o2_input_merged_by_symbolic_link` |
| N1 | no file has appeared, outside every subject root, at a place where the map parse looked for one and found none (its negative inputs, `model.md` §8.6; an image other than the identity) | `verify_job.rs` `f4b_*`, `n1_*`; `crates/slip_kiln/tests/lookups.rs` `missed_*` for the places |
| N2 | every place where the map parse found a file leads, now, to the file it led to, and the inputs that were one file at the map phase are one file now, no more and no fewer (`model.md` §8.8; an image other than the identity) | `verify_job.rs` `o2_link_to_a_found_header_retargeted`, `o2_inputs_merged_by_hard_link`, `n2_*`; `crates/slip_kiln/tests/lookups.rs` `found_*` for the places |
| G2, R2, G3 | the pre-image parsed at step 4 is the map phase's, and the post-image did not change during the job | `verify_job.rs` `g2_*`, `r2_*`, `g3_*` |

The rewrite is what makes a verdict possible, not what makes it safe: a
word it misses or spells wrongly leads the parse into the subject, and G1
or L1 refuses; a path that leads somewhere else outside every root (a
miss of the rewrite) names files that are the same in both images (O2),
and finds no file where the map parse found none (N1), and every
spelling the map parse found a file by reaches that file still (N2).
So `-DROOT="/s"` is safe not because G1 refuses something but because a
string becomes a file name only by naming a directory or a file to the
front end, which a lookup or a read then shows (L1, G1).

The rewrite and the guards resolve paths each with its own resolver, at
different moments: a directory swapped for another (a symbolic link
retargeted) between the parse and the guards' resolution is caught only by
G3, and G3 runs only when there is a finding to localise.

G4 refuses a post command with a response file even when the edit is
correct. It cannot arise from a plan: `slip_cdb` expands every response
file when it reads a compilation database (`spec/cdb.md` §4), so an
observer's command never holds an `@` word; only a command given to
`slip verify` by other means can.

**What remains outside.** A post tree written while step 1 runs is not
seen until G3, which runs only when there is a finding to localise.
Since Kiln WP-2620 (in the pin since WP-066) the lookup log records a
lookup of an absolute name, found (`Found::Absolute`, or `Found::Embed`
for `#embed`) or not (`Found::Missing`; Kiln `kiln_pp/src/resolver.rs:130-145`),
and `slip_kiln::Lookups` lists it where it is, so L1 sees a failed
`__has_include` or `__has_embed` of an absolute name under a subject
root. The log does not name the
`--embed-dir` directories; L1 takes them from Kiln's driver
(`Args::embed_dirs`) and treats every one as tried. The driver's own
probes of the toolchain (the GCC installation, the resource directory)
are not lookups; the directories they give are in the search list, where
L1 sees them, and a toolchain under a subject root is refused through
them. A directory the toolchain gives that does not exist is dropped by
Kiln's driver unseen: a header created there after the map phase is not
a negative input N1 checks (the command's own search directories are:
`model.md` §8.4). Nor are the driver's probes that are no `#include`
form: `-fprebuilt-module-path` and the standard module's directory
(`import`), and a PCH beside an `-include` (one found makes the unit
`rejected`, which is safe). A file system that ignores case can let O2
miss a file the two images spell differently. The command itself is the
plan's (§8, "The command").

Two holes were pinned by tests that waited (`#[ignore = "needs: …"]`,
`crates/slip_cli/tests/verify_job.rs`), both of Kiln's log not
recording a lookup of an absolute name. Kiln's log records it since Kiln
WP-2620 (in the pin since WP-066), and both are closed with no new code:

- **An absolute name looked for and not found** (F7 of the re-check):
  `#if __has_include("<s>/new.h")` with an edit that adds `new.h`.
  `slip_kiln::Lookups` lists an absolute name where it is, whatever the
  form, so L1 refuses it. Test: `f7_absolute_has_include`; the absolute
  name is also a negative input (`crates/slip_kiln/tests/lookups.rs`
  `missed_absolute_name`).
- **An absolute name found, through a link retargeted since, when the
  front end first read its file through another spelling**: `#include
  <cfg.h>` found in `ext-a`, then `#include "/b/lnk/cfg.h"` with `lnk ->
  ext-a`, retargeted after the map phase to a directory with another
  `cfg.h`. The second lookup is in the log, so `Lookups::found` lists
  the place `/b/lnk/cfg.h` in the shard's `found` (`model.md` §8.8) and
  N2 sees it move. Test:
  `n2_absolute_name_first_read_through_another_spelling`.

  With these two closed, every way for the map parse's files to be no longer
  the ones a lookup reaches is refused: a file deleted, changed, made a
  link to another (its real path is no longer its own), or shadowed by
  one that appeared, in a directory that was absent or a duplicate of a
  listed one (O2, N1); a place where a lookup found its file that now
  leads to another (a link retargeted, outside the roots or under one),
  and two inputs made one file, or one file made two, by hard links (N2,
  work package WP-135: `o2_link_to_a_found_header_retargeted`,
  `o2_inputs_merged_by_hard_link`).

F4b of the re-check (a file outside both roots that appears after the map
phase and shadows one the map parse read, with an edit that compensates)
is closed by N1 (work package WP-117): `f4b_outside_header_added_after_the_map`.
The converse, a file outside the roots that the map parse read and that
is deleted (or changed) after the map phase so that the search now finds
another, with an edit that compensates, is closed by O2's second part
(WP-117's fix round): `o2_found_outside_header_deleted`,
`o2_has_include_true_then_deleted`.

**The overlay form.** The image is an overlay (`spec/edits.md` §7.1,
kind `OVLY`): for each file it names, by real path, the size and content
digest the file has in the pre-image and in the post-image, the
post-image's bytes being a blob in the store.

`slip verify --overlay <id>` and `slip declare --overlay <id>` select
an overlay by its `OVLY` content ID in the command's `--store`. The flag
is mutually exclusive with `--root` and `--post`. Both commands resolve the
changed files from the store, leaving the files on disk untouched.

- The post-image is the subject with the content of those files
  replaced. No file is created, removed or moved: the paths of the two
  images are the same.
- **The post command is the observer's command**, unchanged. Nothing is
  rewritten and no word is added, so the paragraph on the textual rule
  does not apply.
- **The subject path of a real path is the path itself.**
- **A rebuilt file is frozen**: an overlay names the files an edit set
  changed, and no edit is made in a rebuilt file, so its post-image is
  its pre-image. An overlay whose `files` name a rebuilt path is
  `unverifiable` (O3, §5.3). A precompiled-header file, a unity main
  file or a generated fragment that only includes owned code, or that
  is included inside a block the edit moves, is the same bytes after
  the build, and verifies as it stands. A rebuilt file that still
  declares an entity under the name a rule says was left is not, and
  guard RB makes the observer `unverifiable`: such a run is verified
  in the tree form. (Regenerated content given with the overlay:
  `docs/wp/WP-165.md`.)
- The front end is given the overlay
  ([KF2](../docs/requests/KF2-overlay-and-file-identity.md)): every read
  of a file the overlay names, by whatever spelling the file is reached,
  yields the post-image bytes; every other read goes to the file system.
  The shard's `inputs` then show, for an overlaid file, the size and
  digest of the bytes the front end was given.
- **Loading.** An overlay can name far more files than one observer
  reads. A job first gives the front end the overlaid files that are in
  the pre shard's `inputs` (every file of the overlay if the pre shard is
  not usable). If the parse then read a file the overlay names that was
  not given (an edit added an `#include`), the job gives those too and
  parses again, until no such file is left. Step 1 is the last of these
  parses; each gives strictly more of the overlay than the one before, so
  their number is bounded by the overlay's files, and the shard does not
  depend on it. A blob is checked against its digest and the overlay's
  size when it is read; one that is absent, does not hash to its name or
  is of another size fails the job (`spec/exec.md` §5.4). Before anything
  is given, the job reads the identity (device and file number, links
  followed) of every overlay file's path, once: an overlay two of whose
  entries are one file now (hard links; two spellings of a name on a
  volume that ignores case) gives that file two post-images, and the job
  fails naming both paths, whatever the observer reads (the run's input
  is wrong, as with a blob that does not match). An entry with no regular
  file at its path now is never given to the front end (it can replace
  only a file that is there): read by the post-image, the parse does not
  find it and the observer is `not_parsed`; listed by the pre shard and
  not read, O2 (ii) makes it `unverifiable` (`is gone since the map
  phase`).
- **What guards it.** G1 and L1 guard the tree form's rewrite and have
  no meaning here: there is no subject root, and reading a subject file that the
  overlay does not name is reading the post-image. In their place are,
  over the `inputs` of step 1 (§5.2 step 2, in this order): G4; O1 (an
  overlaid file was read with the overlay's content, through the overlay);
  O3 (the overlay names no rebuilt file, WP-118);
  O2 (i) (a file that is not overlaid has the content the map phase saw);
  the subject's sums (the overlay was made from the pre-image the map
  phase read, then O2 (ii) over the files the map parse read and the post
  parse did not); N1 and N2 (no header appeared, no found place leads
  elsewhere). A file in only one of the
  two `inputs` lists is not an error: an edit can change what is
  included, and the comparison of digests is what judges that.

### 5.2 Steps

0. Read the **pre shard**: the observer's shard of phase `map` and of
   round `pre`, from the job's store. `pre` is a parameter of the job
   (`Job.post.pre`, `spec/exec.md` §5.2): 0 for `slip verify`
   (`spec/exec.md` §8.7), and the run's own round for the verify phase of
   a transform's run, which maps and verifies in one round
   (`spec/edits.md` §8). It is *usable* if it is there, is `ok` and has a
   `digests` section. A pre shard that is there and is not a valid map
   shard of this observer and round fails the job (`spec/exec.md` §5.4).
   Then, when `Declared.existing_openings` is not empty, the **filter**
   (WP-223 FR1): this observer's active subset of it (§2.1), from the
   pre shard's section 43. It is empty when the pre shard is missing or
   not `ok`, has no section 43, its `files` is not the content id of
   `Declared.files`, or a counter marks the lists incomplete
   (`map.owned.incomplete`, `map.owned.unkeyed`, `map.owned.cause.*`
   above 0). A list blob section 43 names that is missing from the
   store, does not hash to its name, or cannot be decoded fails the job
   (exit 4 under `slip verify`): the store is damaged, and no verdict
   is given. The walks of steps 1 and 6 take the active subset as
   `Options::existing_openings`; the pre-image parse of step 4 walks
   under no rule and takes none. (In a transform's run, reduce's derived
   `Declared` (`spec/edits.md` §6.2) has none; a `--declared` `DECL` passed
   to `slip check` is filtered against the run's own round,
   `params.pre = input.round`.)
1. Parse the post-image: the parse of `spec/model.md` §8.4 with the post
   command, digested as `spec/model.md` §8.5 says with `Declared.rules`,
   the classes of §2.1 (`ReadOnlyFiles` of `Declared.files`: owned,
   rebuilt or read-only, each buffer decided by the subject path of its
   real path; step 6's walk the
   same), the subject paths of §5.1, and detail `differing` from the pre shard's
   group sums (`digest.md` §11; detail `none` if the pre shard is not
   usable). With an image of the overlay form this is the last parse of
   "Loading" (§5.1). If the parse is not `ok`, the shard has that
   outcome, no `digests` and no `verdict`: the observer is `not_parsed`
   (§7), and the job ends. In the same parse, after the walk: the rule
   use of §9.1 when `Declared.rules` is not empty, and the checks of
   §10.2 when the overlay has obligations, and the `rebuilt_use` of
   §9.1.
2. Check, in this order: the pre shard is usable; guards G1, L1, G4, G5, G6
   and, with an image other than the identity, O2, N1 then N2, then RB (tree form), or
   guards G4, O1, O3, O2, the subject's sums, N1 then N2, then RB (overlay form,
   `spec/landed/exec/WP-074.md` §5: G1, L1, G5 and G6 do not run);
   `comparable` (§3). The first that fails makes
   the verdict `unverifiable` with the reason of §5.3, and the job ends.
   Guard W runs before RB, in either form, when the judge of a migration names
   its rule (WP-905).
   L1 reads the lookups of the step 1 parse (Kiln's lookup log, asked for
   by `slip_kiln::ParseOptions::lookups`).
3. Compare group sums (`at_sums`, §4.1). If they are equal and no group
   has an indeterminate unit, the verdict is `verified` and the job ends.
4. Otherwise, with `G` as §4.1 gives it, parse or restore the **pre-image** using the
   observer's own command, digested with no rules, real paths as subject
   paths, and detail for the groups of `G`. Check, in this order: the
   parse is `ok`; guard G2; its `digests`, unit lists apart, are the pre
   shard's. The first that fails makes the verdict `unverifiable`.
5. Apply §4 to the units of the groups of `G` from the two parses
   (`compare_groups`, with the three lists of `Declared`), and make the
   verdict from the comparison with `limit` (§6). A `CompareError` here
   is a defect of the walk, not a fact about the subject: the job fails
   (`spec/exec.md` §5.4), it gives no verdict. With declared sites
   (§4.5) and a `derived_changed` finding on a specialisation that holds
   one, step 4's parse also gives the pre-image's Rule S sides, and the
   post-image is parsed once more for its own (with the same inputs as step 1); Rule S
   then decides those findings before the tier of §4 step 5.
6. When `locate` is positive, name and localise the first `locate`
   findings (§6.1) and the first `locate` entries of `one_sided_derived`.
   Step 4 supplies the pre side, including `only_pre` entries. For the
   post side trace the selected keys on the live unit from step 1 and
   check G3 (§5.3). With no findings, only an `only_post` entry among
   the selected entries needs this trace. On that report-only path a
   failed G3 omits post-side names and sites and keeps `verified`.

**Lifetime of the two images (WP-483).** The job keeps step 1's unit
alive in Kiln's callback through the comparison and localisation. On
the overlay path this is the final iteration of Loading (§5.1). Earlier
iterations can see disk bytes where the edit introduced a new include,
so they must retry with the missing blobs before any comparison. A tree
job runs the post front end once. Localisation needs no further parse
on either path. The completed post shard supplies the outcome, inputs
and parse counters. Only step 1's walk contributes rule use and ownership.

A job that verifies at the sums needs only the post unit. Otherwise the
post tree is still resident while step 4 parses or restores the pre unit.
Both units can contribute to peak memory. On a cold run Kiln executes
each front end on its own scoped thread with its own stack guard. The
post callback waits for the nested pre work before tracing the post side.

Steps 0 to 5 decide the verdict's `kind`, `total`, counts and `used`, and
each finding's `kind`, `key`, `file`, `pre` and `post`. Step 6 fills
`name` and `where` (and the informational `one_sided_derived` names and
first-mark positions) and can change nothing else, with one exception that
only withdraws on the finding path: guard G3.

**Reusing the pre-image in step 4 (WP-483).** A job may restore a
completed Kiln unit from the judge’s scratch space (see `spec/exec.md`
§2). The entry ends at the parse boundary. It includes the AST, written
references with keys, source manager, constant evaluator, requested
preprocessing record, lexer options, main file and buffer-to-input
indices. Each request still runs the walk for its own `G`, with its own
ownership, relaxed scope, edits, claims and comparison. This also applies
to traces and consequence keys selected by the new comparison. The post
request determines whether the full preprocessing record is
needed. Ladder comparisons also require declaration extents for directive
nominees on both sides.

Ordinary entries keep the key `H("slip.verify.pre.v2", ...)`. Ladder
entries use `H("slip.verify.pre.ladder.v1", ...)`. Both use the following
encodings in order, using `spec/model.md` §2 and §7.

1. The complete observer including its command.
2. The key contains the complete environment of the process that parsed.
   Encode a counted list sorted by name, each name and each value a
   separate length-prefixed byte string, without Unicode conversion.
   Duplicate names disable reuse. An absent variable differs from an
   empty one. Even a variable the driver ignores changes the key.
   Only the digest of the request is stored as its id.
3. The running executable’s content digest and the declaration’s rules
   digest, followed by the preprocessing-record boolean. Written names,
   substitution keys and lookup recording are on. Declaration extents
   are on for ladder entries and off for ordinary entries. The restored
   AST must have the corresponding recording mode before the walk runs.
   Other options are at their defaults. Any other combination misses.
4. The list of input file references including path, size and content
   digest, the list of negative paths and the found record (places with
   input indices, then the file-identity classes). All three must exist.

For this key the only source of the executable digest is the optional
`Image` message of `spec/exec.md` §5.2. The worker must have accepted
the identity against its running executable. A missing message, an
unsupported host or a failed identity check bypasses both cache reads
and writes. An independently computed local digest is insufficient.
The ordinary migration driver enables snapshots when its second actual
judge pass starts. The count spans planning rounds and excludes publication
checks. A remaining budget alone never enables the cache. The site-ladder
driver enables snapshots on its first choosing pass so its next image can
reuse them. Later judge and publication checks in that run may use the
cache with the already pinned identity. When disabled, the worker skips
serialization entirely. Standalone verification requests no binary hash.

A writer requires a successful, error-free parse. Its own input list and
lookup records must match the map evidence used for the key. The reader
checks the whole entry against that key, then rechecks every original
input’s real path, size and bytes, N1 and N2 **without excluding subject
roots**, including on an identity job. These checks establish R1 and G2
for the saved parse. R2 compares the freshly walked sums to the current
map shard as usual. Missing evidence, an unreadable executable, a damaged
entry or a failed validation or restore falls back to the ordinary parse
and its guards. The run record distinguishes that work from a hit.

This is a completed pre-image walk only. It cannot continue compilation,
make placement or shadow-preprocessing queries, or supply the post-image
for an edit. Kiln’s written-reference section preserves the miss frame
`DiscardedNoKey` (§18.9.4), which the by-outcome comparison reads. The
separate discarded-only marks on substitution keys (§18.14.14) are
absent after restore at this pin. No pre-image comparison reads them.
A new consumer of a fact absent after restore must require a fresh parse
or carry the fact before enabling reuse.

### 5.3 Guards and reasons

| | Checked | `reason` of the `unverifiable` verdict |
|---|---|---|
| P1 | step 2: the pre shard is in the store | `pre-image: no map shard` |
| P2 | step 2: it is `ok` | `pre-image: the map shard is <status>` |
| P3 | step 2: it has a `digests` section | `pre-image: the map shard has no digests` |
| G1 | step 2, tree form: no entry of the post-image parse's `inputs` is under a subject root (§5.1, by identity) | `post-image: read <path>, a file of the subject` (the first such entry) |
| L1 | step 2, tree form: the resolution from the post command's `directory` (§5.1) of each directory of the search list, of the directory that would hold each place a lookup tried, and of the directory of each file read as the front end spelled it, looks no name up in a directory under a subject root, except the name of a post root in it | `post-image: searches <dir>: <subject dir> is a directory of the subject`; `post-image: looked for <name> in <dir>: <subject dir> is …`; `post-image: read <name>: <subject dir> is …` (the first, in that order; `<subject dir>` the first directory of the subject the resolution looked in) |
| G6 | step 2, tree form other than the identity, after G5 and before O2, with or without the run's files: (i) for every file the post-image parse read, resolving the path as the front end spelled it (from the post command's `directory`), every symbolic link followed at a place under a post root (`p/D/n`) is, at `s/D/n` in the subject, a symbolic link with the same target bytes; (ii) for the real path `p/Y` of each file read under a post root, its subject path `s/Y`, resolved in the subject component by component up to the first component that does not exist, has no symbolic link among its existing components; (iii) for every place the parse looked at, as the front end spelled it from the post command's `directory` (each directory of the search list, each location tried, found or not, each file read), whose walk in the file system (component by component, symbolic links followed) is under a post root and then under none (*leaves the post root*), the same route walked from the subject (from the subject's counterpart `s/D` of the first directory `p/D` under a post root the walk was in, with the components it had left there) ends at the same place. A place is the real path the walk reached with the components it could not resolve (from a missing component, or one under a file); the post walk's place is taken to the subject when it is under a post root (a route that leaves and comes back in must come back to the subject's counterpart). A walk that follows more than 40 symbolic links is refused. A link with an absolute target passes (i) only with the same bytes in both trees; with other bytes it is refused, and must be: in place of the subject the post tree's link names what it names now, which is not the subject's | (i) `post-image: <spelled path> follows the link <p/D/n>, which is <a directory, a file, missing, or a link to <target>> in the subject`; (ii) `post-image: <p/Y> stands for <s/Y>, which the subject reaches through the link <s/…>`; (iii) `post-image: <searches <d> \| looks for <name> in <d> \| reads <name>>, which leaves the post root: <place> here, <place> from the subject`, or `…, which leaves the post root: more than 40 symbolic links <here \| from the subject>` (the first; (i) over every file read, then (ii), then (iii) in the order of the places above) |
| G4 | step 2: no word of the post command after `argv[0]` is a response file (`@` and a name, as Kiln's driver reads one) | `post-image: the command names the response file <word>, whose words slip cannot examine` |
| G5 | step 2, tree form: the post command's map pairs (§5.1) are consistent: (a) none other than the identity has a post prefix that is empty or holds `=`; (b) when one pair's post prefix is a prefix of another's, the first applied to the second's post prefix gives the second's written prefix; (c) no `-fmacro-prefix-map=` or `-ffile-prefix-map=` of the command's own (alone, after `-Xclang` or `-Xpreprocessor`, in a `-Wp,` list) has an old prefix prefix-related to a post or written prefix of a pair other than the identity; (d) no `#line` name of the post parse begins with the post prefix of such a pair; (e), checked first: the post prefix of each pair other than the identity and the roots' is under a post root, by real paths; (f), checked last: the command's directory, and every path-bearing word with a `..`, walks names of the subject's directories that have the same kind in the post tree, and has no `..` after a component that does not exist | (a) `post-image: <word> is rewritten to <path>, which no -fmacro-prefix-map word can map back`; (b) `post-image: <word> and <word> spell the files under <post prefix> differently (<pair> and <pair>)`; (c) `post-image: <option word> maps <old>, which overlaps <prefix> of <word>; slip does not compose prefix maps`; (d) `post-image: the #line name <name> begins with <post prefix>, which the post command maps`; (e) `post-image: <word> is spelled through the subject and leaves it (<post prefix> is under no post root)`; (f) `post-image: <word, or "the directory <dir>"> walks <path>, which is <kind> in the subject and <kind> in the post tree` or `post-image: <word> has a `..` after <path>, which does not exist; slip cannot tell where it ends` |
| O1 | step 2, overlay form: first, every entry of the post-image parse's `inputs` that is an overlay file (by path, or else by identity, device and file number now) was read by the front end through the overlay (`slip_kiln::Unit::overlaid`; a path consulted and not entered, as by `__has_include`, only if the overlay file was given); then every entry whose path the overlay names has the overlay's `post` size and content digest | `post-image: <path> was not read through the overlay` (the first such path, in path order, of the first part, then of the second) |
| O2 | step 2, overlay form, and tree form other than the identity: (i) every entry of the post-image parse's `inputs` whose path the overlay does not name (tree form: that is under no post root) and the pre shard's `inputs` also list has the size and content digest the pre shard gives it; (ii), tree form, after (i): every entry of the pre shard's `inputs` that is under no subject root (`Resolver::under_subject`, judged on the path as recorded: when the nearest of the path and its ancestors that exists now is not its own real path, a link made since, the entry is taken as under no root) and whose path the post-image parse's `inputs` do not list (the same identity as (i): the path's bytes; both are real paths) is, now, links followed, a regular file whose real path is the path itself (the map parse recorded real paths) and of the size and content digest listed; overlay form: (ii) runs within the subject's sums, over every entry of the pre shard's `inputs` the post-image parse's do not list (there is no subject root) | (i) `pre-image: <path> changed since the map phase` (the first such path, in path order), followed, when the path is a rebuilt file, by ` (a rebuilt file under no root: give its directory as a root)` (WP-118), or, overlay form, when the entry is an overlay file by identity and not by path, `pre-image: <path> is another name of the overlay's <overlay path>`; (ii) `pre-image: <path> is gone since the map phase (run `slip parse` again)` when no regular file is there, `pre-image: <path> now leads to <real path>, not the file the map parse read (run `slip parse` again)` when its real path is now another, `pre-image: <path> changed since the map phase (run `slip parse` again)` when its size or content differs or it cannot be read (the first such path, in path order) |
| N1 | step 2, tree form other than the identity, after O2, and overlay form: the pre shard has a `negatives` section (`model.md` §8.6), and no path of it at which a file now exists is, in the tree form, outside every subject root, judged by the file's real path now (links and `..` resolved; `Resolver::under_subject`, its directory by identity), not by the path as written (`s/../ext/h.h` is outside); in the overlay form none may exist. A file exists as Kiln's lookup decides it: the path, links followed now, names a regular file that can be opened (a directory, a dangling link, a device, a file that cannot be opened are none) | `pre-image: the map shard has no negative inputs (run `slip parse` again)`; `pre-image: <path> appeared since the map phase` (the first such path, in path order) |
| S | step 2, overlay form, after O2 (the subject's sums): every entry of the pre shard's `inputs` whose path the overlay names has the overlay's `pre` size and content digest (the overlay was made from the pre-image the map phase read); then O2 (ii), over every entry | `pre-image: the overlay was made from another <path> than the map phase read` (the first such path, in path order); then O2 (ii)'s |
| O-spans | step 2, overlay form (`OVLY` version 2 with spans, WP-188): for every loaded file of the overlay, the pre bytes on disk match `file.pre` and outside `file.spans` `pre` and `post` are byte-for-byte equal gap by gap and end with equal tails (`edits.md` §7.1) | `overlay: spans do not match the contents` |
| N2 | step 2, tree form other than the identity, after N1, and overlay form (with no subject root, every place): the pre shard has a `found` section (`model.md` §8.8), and (i) for each place of it in path order, under a subject root or not, the place as written, walked now (its real path; when it does not exist, the real path of its deepest prefix that does, then the rest as written), is the path of the input it led to, or the place and that input are now the same file (device and file number, links followed: a hard link the front end read as the input's buffer); (ii) after (i), twice, for each two inputs of the pre shard: each at its recorded path, and each taken where the post parse would read it (an input under a subject root, as O2 (ii) judges it on the path as recorded, at its post tree's counterpart `p/x`; any other at its path); of each pair both of whose members exist there: they are one file there (device and file number, links followed) exactly when one class of the section holds both | `pre-image: the map shard has no record of where its lookups led (run `slip parse` again)`; (i) `pre-image: <place> now leads to <walk>, not to <input> (run `slip parse` again)` (the first place); (ii) `pre-image: <a> and <b> are one file now, two at the map phase (run `slip parse` again)` or `pre-image: <a> and <b> were one file at the map phase, two now (run `slip parse` again)` (the first pair `a < b` of either comparison, by index into `inputs`, the inputs' recorded paths) |
| W | step 2, only when the judge of a migration names its rule: every argument-dependent lookup of the step 1 parse that the extraction of `migrate.md` §2.2, kind 7, reads is whole for the move, by item (8) there; its world is the one the plan declares | `lookup_unknown: <text of item (8)>`, the text the extraction stops with |
| RB | step 2, tree form other than the identity and overlay form, after the form's other guards: no row of the step 1 walk's `declares` (§9.1) with `left > 0` names a **frozen** rebuilt file: in the overlay form any rebuilt file, in the tree form one whose subject path is under no subject root. Rows that only have `mapped` or `left_kept` are accounting (WP-118) | `post-image: <file> is rebuilt and still declares an entity under the name rule <index> says was left; an overlay holds no regenerated file (verify a post tree: slip verify --root … --post …)`; tree form: `post-image: <file> is rebuilt, is under no root of the image, and still declares an entity under the name rule <index> says was left; give its directory as a root (--root <dir> --post <regenerated dir>)` (the first such row, by file then rule) |
| O3 | step 2, overlay form, beside O1: no path of the overlay's `files` has class rebuilt under `Declared.files` (WP-118) | `post-image: the overlay names <path>, a rebuilt file` (the first, in path order) |
| C | step 2: `comparable(pre, post)` | `digests: <its message>` |
| R1 | step 4: the pre-image parse is `ok` | `pre-image: no longer parses (<status>): <message>` |
| G2 | step 4: its `inputs` are the pre shard's `inputs`, entry for entry | `pre-image: <path> changed since the map phase` (the first path, in path order, whose entry is not the same in both lists or is in one only) |
| R2 | step 4: its `digests`, unit lists apart, equal the pre shard's | `pre-image: its digests are not those of the map shard` |
| G3 | step 6 on the finding path requires the trace's `tu` digest to equal step 1's and the effective post inputs to be unchanged as defined below. On the report-only `only_post` path a failure omits post-side names and sites and keeps `verified` | `post-image: changed during the job` |

`<status>` is the name of the status (`diagnosed`, `rejected`, `failed`);
`<message>` the outcome's message; a path is written as its bytes where
they are UTF-8, else with each other byte as `\xNN`. The reason is then
cut as §6 says.

- **G1, L1, G4, G5, G6 and O2** are the tree form's safety argument (§5.1, "Why
  a wrong `verified` cannot come of it"). With the identity image there
  is no root: G1, L1, G6 and G5 hold trivially, and O2 is not checked, since
  every change since the map phase is then the edit compared. G4 is
  checked with every image: Kiln's driver reads a response file from the
  disk as it is when the job runs, and nothing records what it read
  (`kiln_driver/src/rsp.rs`). A command from a plan names none (the plan
  expands them, `spec/cdb.md` §4).
- **O1 and O2** say that what was parsed is the post-image the overlay
  describes over the pre-image the map phase saw: the overlay reached
  the front end for every overlaid file it read, and no other file
  changed under the run. O2 is checked even when the comparison ends at
  the sums, where G2 is never reached. Its second part covers what the
  first cannot see: a file the map parse read that the post parse did
  not, because it is gone (the search then ended elsewhere: a header
  deleted with another behind it, a `__has_include` now false) or
  because the edit no longer includes it (then it must be unchanged, or
  the pre shard no longer describes the pre-image). The map parse
  recorded real paths, so a recorded path whose real path is now another
  (replaced by a link to another input: two files merged into one) is
  refused though its bytes are the same; and the subject filter is
  judged on the path as recorded, so a link made since into a subject
  root does not hide a recorded input. It reads and hashes
  only those files: none when the post parse reads the headers the map
  parse read.
- **N1** is O2's counterpart for what the map parse did not read: O2
  compares the files both parses read, N1 that no file appeared where
  the map parse looked and found none, so that a search now ending
  elsewhere (a file shadowing one the map read, a `__has_include` now
  true) is a drift. It is checked whatever the comparison finds, before
  it. A negative under a subject root is not checked: the tree form's
  post parse does not look under the subject (L1), and a file there is
  the subject's, which the pre-image parse of step 4 checks (G2); a file
  the edit adds is in the post tree. A negative under a post root, or
  reached through a link into one, is checked: the post parse reads the
  post tree, and the map parse did not find the file there. With the
  identity image it is not checked, as O2. A pre shard without the
  section (written before work package WP-117, or by another writer) is
  refused: `slip parse` writes it again.
- **N2** is N1's counterpart for what the map parse found: N1 sees a
  search that now ends earlier, N2 a place where a lookup found its file
  that now leads to another (a link retargeted since: the place is
  walked as written, so a link anywhere on the way is seen), and inputs
  merged into one file, or one file split in two, by hard links. O2
  cannot see either: the file read is still there, unchanged, at its own
  real path. It does not judge whether a file exists or what it holds
  (O2 does, for what is outside the subject; the post tree, for what is
  under it): a file deleted since walks to its own path, which is the
  input's, and passes. It compares two routes and two identities, never
  device numbers across hosts: the section records the partition, and
  both sides of each comparison are read now. **Under a subject root**
  it is checked all the same, unlike N1: the place `s/lnk/h.h`, `lnk` a
  link in the subject to a directory outside, leads where `lnk` leads,
  which the post tree's copy of the link may lead to as well (G6 sees
  the same link in both trees and passes); and the place as written
  says nothing of where it leads (`s/../lnk/h.h` is outside). A place
  that led to a subject file and still does passes, whatever the edit
  did to the file, since the walk is the same. (ii) compares the
  recorded partition twice, every pair each time, and each comparison
  answers its own question.

  **At the recorded paths** the question is whether the map shard is
  still what a map parse would give: of the outside as it is now, and of
  the subject's files as they are now. The front end's buffers and
  `#pragma once` follow identity, which no content check sees. An
  outside `y.h` made a hard link of a subject `x.h` passes every content
  check, yet a map parse now enters only one of them
  (`n2_outside_input_made_one_file_with_a_subject_input`). For two
  subject inputs this is stricter than the claim needs (§5.1, "The
  claim"; `n2_two_subject_inputs_made_one_file`).

  **Where the post parse reads them** (a subject input at its post
  tree's counterpart, an outside input at its recorded path) the
  question is whether the partition the post parse sees is the recorded
  one. The post tree as verified must be the post tree as delivered, and
  a delivery that copies bytes (`cp` or `rsync` without `-H`, an applier
  that writes contents) makes two files of one again. So the post tree's
  `b.h` made a hard link of its `a.h`, with an edit that compensates, is
  refused (`n2_two_subject_inputs_made_one_file_in_the_post_tree`), as
  is an outside file made a hard link of the post tree's counterpart
  (`n2_outside_input_made_one_file_with_the_post_counterpart`). The
  converse is refused too: an outside file and a subject file that were
  one at the map phase, with a post tree that is a copy, is the case
  where an edit of the subject's file in place would change the outside
  one, which the post tree does not show
  (`n2_one_class_subject_and_outside_post_copy`). This refuses nothing
  legitimate: a post tree of hard links to the subject keeps the
  subject's partition, and never merges two distinct subject files.

  Two inputs that were one file at the map phase and still are
  (stores that deduplicate) pass. With the identity image it is not
  checked, as O2. With the overlay form it is checked over every place
  (there is no subject root): the overlay form reads the subject on disk
  as its pre-image, so it checks the sums of the subject's inputs and the
  subject's negatives on every run (§5.1, "The claim";
  `spec/landed/exec/WP-074.md` §5). A pre shard without the section (written before work
  package WP-135, or by another writer) is refused: `slip parse` writes
  it again.
- **G2 and R2** say that the pre-image parsed in step 4 is the one the map
  phase saw. The verdict is about the subject as the map phase read it
  (§5.1, "The claim"), and these two are the only guards that read the
  subject on disk, at step 4 only. So a subject edited in place after the
  map phase is not refused at the sums. In tree form it verifies when the
  post tree is equivalent to the subject as the map phase read it. With
  the identity image ("the tree now" against "the tree as planned") it
  verifies when the edit in place is equivalent. When it is not, it is
  `unverifiable`, never `mismatch`, because there is no pre-image left to
  compare units with.
- **G3 (WP-483).** Tracing the retained post unit ties the trace to the
  bytes actually parsed. A concurrent edit can still make the image on
  disk differ from those bytes. Before step 4, keep the mapped command,
  the missed places (§8.6 of `spec/model.md`), the input each successful
  lookup reached and the classes of inputs that were one file (§8.8).
  At localisation require the same command, no file at a missed place,
  and the same bindings and classes. Each disk input must still be a
  regular file at its recorded real path with its recorded size and
  content digest. For the overlay, resolve the entries supplied to the
  final parse again by device and file number. Each overlaid input must
  still resolve at its real path to an entry with the recorded size and
  content digest of the checked blob. A disk read must still be a disk
  read. A file consulted without entering it uses the effective bytes
  under those same bindings. Failure to establish any of these facts
  fails G3. The check observes the filesystem at localisation and does
  not lock it against further writes.

### 5.4 The post shard

The shard of phase `verify` and the job's round has the plan's observer
id; the outcome, `inputs` (real paths, in the post-image) and counters of
the step 1 parse; the counters of step 1's walk and those of §7; the
`digests` section of step 1 **without unit lists**; and the `verdict`.
Unit lists are not stored: while a corpus has indeterminate units every
group is in `G`, the lists would be the whole translation unit for every
observer, and nothing reads them. M2 adds three sections: `binding`
(§9.1) in every shard a verify job writes, whatever its outcome;
`rule_use` (§9.1) and `spellings` (§10.4) in an `ok` shard, when there
are rules and when there are obligations.

Its content is a function of the post-image's inputs, the pre shard,
`Declared`, the image, `limit` and `locate` (and of the pre-image's
inputs, which G2 ties to the pre shard).

### 5.5 Unchanged observers

An observer is **unchanged** in a round if the image changes no file at
all, or if (a) no file in the `inputs` of its pre shard is modified or
deleted and (b) the image creates no file. Its post-image is its pre-image
byte for byte; it gets no job and the verdict `unchanged`, whatever the
rules are: rules are a device for comparing, not a property of a program
that did not change. Condition (b) is there because a created file can be
found by an `#include` or a `__has_include` that found another file, or
nothing, before; a shard does not record the lookups that failed ("Open
questions").

**Not in M1.** Deciding "unchanged" needs the set of files an image
changes, which an overlay states and a tree does not. In M1 every selected
observer gets a job and no observer is `unchanged`; the state exists in §7
for M2. Invariants (a) and (b) are run with the identity image and no
rules (`spec/harness.md` §9).

**In M2**, with the overlay form, the files the image changes are the
overlay's, and it creates none: an observer is unchanged when no file of
the overlay is in the `inputs` of its pre shard. Two things limit that:

- With a rule table that is not empty, "whatever the rules are" holds
  for the observer's own verdict and not for the run: §9 needs to know
  that the observer has no entity a rule renames, and nothing in a pre
  shard says so. In such a run an observer that would be unchanged gets
  a verify job all the same (`spec/edits.md` §8.2). Its post-image is
  its pre-image; the job is there for its `rule_use`.
- **Rule U** (`slip check`, `slip rename`; `Report::add_unchanged_with_job_at`).
  In such a run, an observer is `unchanged` when the trusted identity
  check of `spec/edits.md` §8.2 holds of its map shard (no input is an
  overlay file, by path or by identity, and every overlay file has an
  identity: an overlay creates no file, `spec/edits.md` §7.1), its job's
  shard is accepted by §7 with the verdict `verified` or `mismatch`, and
  no `Use` of its `rule_use` has `via` other than 0 (no rule matched a
  key of it, so its digests are the empty table's, `digest.md` §3.4).
  The job still runs: its `rule_use`, `binding`, `spellings`, ownership
  and other sections are checked and folded exactly as for its own
  verdict, so a stale observer (§9.2) still makes the run not verified.
  Only the comparison's verdict is replaced: the observer adds no
  finding, no tier and no used exemption; its notes (§4.4) are folded
  for information and make no finding under `--strict-names` or
  `--strict-strings`; it counts as compared for the closed-world check.
  A job that ends `unverifiable`, `not_parsed` or `failed` keeps that
  state. **Why `via` must be 0.** Rules match the key the edit
  produces (§2.1): an identical image in which a rule matched a key
  holds an owned entity that already had the new name. That is not
  stale (§9.2 counts `direct` and `kept_via`), and only the comparison
  sees it. Counterexample: `h.h` defines `inline int f(int x) { return
  x + 1; }` and two observers include it; `c.cpp` does not, and defines
  `inline int renamed(int x) { return x * 2; }` and `int c() { return
  renamed(1); }`. Renaming `f` to `renamed` leaves `c.cpp` byte-identical
  with `via` 1 and `direct` 0, and the program then has two different
  inline definitions of `renamed(int)`. Its comparison is `mismatch`
  (the key `renamed` in the pre-image is `f` in the post-image), and the
  verdict stands. An observer that still holds the old name `f` matches
  no rule: Rule U applies, and it is stale by `direct`. **Invariant**:
  an observer Rule U makes `unchanged` has equal group sums in its two
  walks (Kiln and the walk are deterministic, and the empty table is
  applied to the same bytes by both); the report counts the others
  (`verify.unchanged.walks_differ`, §7.1 `identical`), and a count not
  0 is a determinism defect (`spec/harness.md` §9.6).
- **The judged control** of `slip migrate run` (`--judged-control`, WP-623)
  uses Rule U too. There response files are inputs, and a reader with text for
  the assembler or the linker that could name what the move renames is compared
  (`spec/landed/migrate/WP-623.md` §3).
  `slip verify` and the other modes of `slip migrate run` do not use the rule.
- An observer whose pre shard is not usable is never unchanged: there is
  no `inputs` to decide it from.

## 6. Verdicts and findings

Section 21 of a shard of phase `verify` (`spec/model.md` §8), present when
the outcome is `ok`:

```
Verdict := kind:      VerdictKind
           pre:       digest            content id of the pre shard compared against; zero if there was none
           rules:     digest            rules_id
           reason:    str               for `unverifiable`; else empty
           only_pre:  uv                derived keys counted by §4 step 3; 0 when the comparison ended at the sums
           only_post: uv
           used:      list<KeyId>       exemptions that prevented a finding, sorted
           total:     uv                number of findings
           findings:  list<Finding>     the first `limit` of them (default 64) in the order below

VerdictKind := verified = 0 | mismatch = 1 | unverifiable = 2

Finding := kind:  FindingKind
           key:   opt<digest>           always present in a verdict of this spec ("Open questions")
           file:  bytes                 below
           pre:   opt<digest>           below
           post:  opt<digest>
           name:  str                   the entity as a person would write it; for the report only
           where: opt<Where>            §6.1

FindingKind := changed = 0 | removed = 1 | added = 2 | indeterminate = 3
             | derived_changed = 4 | derived_indeterminate = 5
             | derived_only_pre = 6 | derived_only_post = 7          (WP-155)
             | side_effect_unplaced = 8                              (WP-631)
```

Findings are ordered by `(rank, file, key)`: `file` and `key` by their
bytes, and `rank` from the kind:

| Kind | Number in the format | Rank |
|---|---|---|
| `changed` | 0 | 0 |
| `removed` | 1 | 1 |
| `added` | 2 | 2 |
| `derived_changed` | 4 | 3 |
| `derived_only_pre` | 6 | 4 |
| `derived_only_post` | 7 | 5 |
| `side_effect_unplaced` | 8 | 6 |
| `indeterminate` | 3 | 7 |
| `derived_indeterminate` | 5 | 8 |

- The findings that say a unit differs come before those that say a unit
  is unknown: a `derived_changed` finding is within the first `limit`
  (and the first `locate`, §6.1) however many indeterminate units the
  observer has.
- The rank is not the kind's number and is not written: the numbers of
  `FindingKind` in the format do not change. The decoder checks the order
  by rank (`spec/model.md` §8.3 rule 4b). No verify shard was written
  under the earlier order (by number): the verify job (§5) is the first
  writer.
- No two findings are equal in all three, so the first `limit` are
  determined.
- The report's groups (§7.1) use the same rank. `names_changed` and
  `strings_changed` (WP-188) are not `FindingKind`s and are never in a verdict:
  a `names_changed` note (§4.4) is in the shard's `names` section, and a
  `strings_changed` note (§4.4) is in shard section 58 (`relaxed`,
  `Accepted.strings > 0`). Only the report makes them findings, under
  `--strict-names` and `--strict-strings` (§7.1), ranked together after every
  kind of this table.

`pre`, `post` and `file` are defined on what §4 looked at, so that they too
are the same whether or not the comparison was restricted to `G`:

- For `changed`, `removed`, `added`, `derived_changed`, `derived_only_pre`
  and `derived_only_post`: `pre` is the
  digest in `R(k)` when `R(k)` has exactly one element (counting
  multiplicity), else absent; `post` likewise from `A(k)`. `file` is the
  file of the first group, in the order of `(class, file)`, among the
  groups of the multiset the finding is about (the declared and `tu`
  groups for `D`, the derived groups for `V`) whose units, flags
  included but bit 1, are not the same in both images, that holds a unit of the key
  in the pre-image; if there is none, in the post-image. (There is one: a
  key with a difference has a unit in a group that differs; were there
  none, it would be a defect of `slip_verify`, which stops with
  `unreachable!`.) A group that holds the key but does not differ is
  skipped even when it comes first. The group named need not be where the
  key itself changed: it can differ on account of another unit.
- A group **differs** when the other image has no group of its
  `(class, file)`, or has one whose unit list, flags included but bit 1
  (which no group sum holds, step 1), is not the same. Groups are paired across the images by `(class, file)`; so given
  only the groups of `G` the comparison decides the same as given all
  groups, since a group outside `G` has the same units in both.
- For `indeterminate`, `derived_indeterminate` and `side_effect_unplaced`: `pre` is the digest of
  the key's indeterminate unit in the pre-image when there is exactly one
  such unit (counting multiplicity: one unit in two groups is two), else
  absent; `post` likewise. `file` is the file of the first
  group, in the order of `(class, file)`, that holds an indeterminate unit
  of the key, whether or not the group differs, in the pre-image if it has
  one, else in the post-image.
- Declared groups sort before the `tu` group (class order), so a key with
  units in both reports the declared group's file.

The comparison (§4.3) leaves `name` empty and `where` absent; they are for
the report and are filled by step 6 of the job (§6.1).

A verdict is made in one of three ways:

- **From a comparison**: `mismatch` if there is a finding, else
  `verified`; `total` is the number of findings, `findings` the first
  `limit`; `only_pre`, `only_post` and `used` as the comparison gives
  them, also for `verified`; `reason` empty.
- **At the sums** (§4.1 step 1): `verified`, `total` 0, no finding,
  `only_pre` and `only_post` 0, `used` empty, `reason` empty. It equals
  the verdict of an empty comparison.
- **`unverifiable`**: `reason` cut to at most 4096 bytes at the last
  character boundary at or before byte 4096; an empty reason (also one
  whose cut is empty) becomes `no reason given`, so that the verdict has
  the non-empty reason `spec/model.md` §8 requires. `total` 0, no finding,
  counts 0, `used` empty.

### 6.1 Names and localisation

Names and places are for people. They are outside the trusted base: no
verdict depends on them (§5.2), and a `Where` that points at the wrong
token is a defect of the report, not of the verification. They are made
for the first `locate` findings of a verdict, in its order; the other
findings keep an empty `name` and no `where`.

**Names.** A unit's name is the entity as a person would write it. Every
form the walk makes (`crates/slip_digest/src/names.rs`):

| Unit | Name |
|---|---|
| a namespace, class, enumeration, variable, alias, template, concept, member | its qualified name: `ns::C::m`, `(anonymous namespace)::x` |
| a function | its qualified name and its parameter types as Kiln prints canonical types, with `this ` before an explicit object parameter, then ` const`, ` volatile`, ` &` or ` &&` for a member's qualifiers, then ` requires ` and the trailing requires-clause as written: `ns::f(int, char *)`, `ns::C::m() const`, `C::f(this C &)`, `A::f() requires true` |
| a function template | its template head, its return type (none for a constructor, destructor or conversion function), then as a function, the parameter types as the pattern's: `template <class, int> void ns::f(type-parameter-0-0)` |
| a template head (of a function template, a deduction guide template, a constrained partial specialisation) | `template <`, each parameter by its kind, `>`, then ` requires ` and the head's requires-clause as Kiln writes it if it has one. A type parameter is `class`, or its type-constraint in place of `class`: the concept and the arguments after the first, `C`, `C<int>`; a non-type parameter its type; a template template parameter its own head and ` class`, ` auto` or ` concept`; `...` after a pack: `template <C2> void f(type-parameter-0-0)`, `template <class> requires C<T> void f(type-parameter-0-0)` |
| a deduction guide | `<deduction guide for S>` and its parameters as a function: `<deduction guide for S>(char)`; a deduction guide template with its head and return type as a function template |
| a friend function keyed in the class that befriends it (digest-kinds §3.3 `function`) | the class's name, `::friend `, then the function's: `A<int>::friend k(int)`, `C::friend template <class> void g(type-parameter-0-0)` |
| a partial specialisation | as a specialisation, with its pattern for the arguments; if its head has a type-constraint or a requires-clause, the head first, which is what tells two partial specialisations of one pattern apart: `S<type-parameter-0-0 *>`, `template <class> requires C2<T> S<type-parameter-0-0 *>` |
| a function template specialisation | the template's qualified name, its template arguments as a specialisation's below, then the parameter types and qualifiers as for a function: `legacy::take<int>(int)`, `legacy::log<legacy::Mine>(legacy::io::out &, const legacy::Mine &)` |
| a specialisation | the template's name and its canonical arguments as Kiln prints them, with every entity an argument names written by its qualified name (`ns::S<ns::T>`, never `ns::S<T>`: two classes `T` of two namespaces are two specialisations), and except that a null pointer argument whose type is not `std::nullptr_t` is written `(T)nullptr`: `ns::S<int>`, `N<(int *)nullptr>` |
| an unnamed class or enumeration | its scope and `(anonymous K for n)` when it is named by a declarator, typedef or member (digest §3.3), else `(anonymous K N)`, `N` its ordinal among the unnamed types of its scope, else `(anonymous K)`; `K` the class-key or `enum`: `(anonymous struct for P)`, `ns::(anonymous enum 1)`; its members are named under it |
| the unnamed object of an anonymous class (an anonymous union's member object) | its scope and `(object of ` the class's name `)`: `S::(object of (anonymous union 0))` |
| any other entity Kiln prints no name for (an unnamed bit-field) | its scope and `(unnamed N)`, `N` its ordinal (digest §3.3), or `(unnamed)` |
| the variable of a structured binding declaration | its scope and its bindings: `[a, b]`, `n::[a, b]`. The key is named by the first binding only (digest-kinds §5.2); the others are in the name for people |
| the holding variable of a tuple-like binding `a` | `a (holding variable)` |
| a name-independent non-static data member (digest-kinds §3.3 `field`) | its qualified name and ` (name-independent N)`, `N` its ordinal: `S::_ (name-independent 1)` |
| a using-declaration | its scope and `<using ` its qualifier and name `>`: `<using B::f>`, `D::<using B::B>` for an inheriting constructor |
| a using-shadow | its scope and `<shadow ` the plain name of its target `>`: `D::<shadow B::f(int)>` |
| a friend declaration | its scope and `<friend ` what it names `>`: `C::<friend f(int)>`, `C::<friend D>` |
| a using-directive, a using-enum | its scope and `<using_directive n>`, `<using_enum E>` |
| a `static_assert`, file-scope `asm`, `consteval` block | its scope and `<static_assert>`, `<asm>`, `<consteval_block>`. These are content-keyed (digest §3.3): two of one scope have the same name and cannot be named one by one, only by their scope; a finding on one is told apart by its `where` |
| a template parameter object | its scope and `<template_param_object>` |
| a `default_argument` unit (digest-kinds §11.4) | its function's or field's name and `::<default_argument n>`, `n` the parameter's index: `X<int>::f(int)::<default_argument 0>` |
| a resolved unit (digest-kinds §11.1) | its owner's name and `::<` the property `>`, with its discriminator after a space: `S::<key_function>`, `f(int)::<default_immediates 0>`, `X<int>::f(int)::<default_argument 0>::<default_immediates>` |
| a nominee unit (`digest-kinds.md` §11.12) | the name of the unit that holds the declaration, and `::<K n>`, `K` the declaration's kind (`using_directive`, `namespace_alias`, `using_declaration`, `using_enum`) and `n` its ordinal: `g(int)::<using_directive 0>` |
| an operand unit (`digest.md` §2.4) | its parent's name, as its parent's unit is named, and `::<operands>`: `v::<operands>`, `S<N::A>::<definition>::<operands>`, `M::<friend It<type-parameter-0-0, 0>>::<operands>` |
| the order unit | `<order>` |

The plain name of an entity a unit refers to (a shadow's target, what a
friend names) is its qualified name with a specialisation's arguments and
a function's parameters, or a function template's name as above.

A qualified name names every namespace on the way, an inline namespace
too (`legacy::v2::Mine`, never `legacy::Mine`: both can exist in one
image), although Kiln and other compilers leave inline namespaces out
of what they print.

Two units of one image with different keys have different names, except
the units of one colliding key (digest §10) and the content-keyed kinds
above: everything a key holds that the parts above would not show (a
requires-clause, a type-constraint, a null pointer argument's type, an
explicit object parameter) is printed. `crates/slip_digest/tests/determinism.rs`
`keys_and_names_are_unique` checks it over every pair test.

A requires-clause is printed as Kiln writes the expression of the
declaration the name is read from; for a member of an implicit
instantiation that is the pattern's, so its template parameters keep the
pattern's names: `X<int>::~X() requires (sizeof(T) == 4)`.

A finding's `name` is the name of the key's unit in the pre-image when the
pre-image has one, else in the post-image, where it is the name written
there (the new name of a relocated entity; the key is the mapped one). If
units of one key have different names (a collision, two namespaces merged
by a rule), it is the first in the order of their bytes. It is cut to 4096
bytes at a character boundary. `slip declare` (§2.3) resolves the same
names.

**Traces.** For a list of keys the walk can produce, for each unit that
has one of them, a **trace**:

```
Trace := key: KeyId, digest: digest
         stream: bytes                the unit's stream (digest.md §4), as hashed
         marks:  list<Mark>           ascending by offset
         refs:   list<RefAt>          ascending by offset, not overlapping
Mark  := offset: uv                   the stream's length when the walk began to write the node
         node:   str                  the node's kind: the variant's name in Kiln's `ExprKind` or
                                      `StmtKind`; for a unit's first mark, the name of its key kind;
                                      `declarations` for a declarations mark (below); `written name`
                                      for a site-9 entry's mark (below)
         file:   bytes, line: uv, column: uv      subject path, line and column of the node's location in
                                                  the physical file (a `#line` directive does not
                                                  move it); empty, 0, 0 if it has none
RefAt := offset: uv, len: uv          a digest field of the stream (32 bytes) whose value is
         key:   KeyId                 the key of a unit of this image: a reference to it
```

- A mark is made where the walk begins a unit (offset 0, at the unit's
  **place**, below) and where it begins a statement or an
  expression inside one, and a **declarations mark** where a
  declaration's stream (`digest.md` §5.1) ends its `DeclNode` rows and
  begins the rows merged over its entity's declarations (scope,
  attributes, template maps, module rows), at that entity's place. A
  difference in those rows is at the declarations mark: at the entity,
  not at the redeclaration that differs. The `DeclNode` rows themselves
  (the declaration's type, its specifiers) have no mark: a difference
  there is at the unit's mark or at the last expression before it. Types and constant
  values are written as digests (`digest.md` §4.2) and have no mark of
  their own: a difference inside one is at the mark of the node that
  holds it. The same holds for any part of a unit the walk hashes apart
  and writes as a digest.
- A trace is made by writing the unit's stream **again**, after the walk,
  with the marks recorded. It is a trace only if the bytes written the
  second time hash to the unit's digest; otherwise the unit has no trace
  and its finding no `where` (counted: `verify.traces.unstable`, §7.2),
  which is also a defect of the walk to report: a unit's stream must not
  depend on when it is written. The walk that produced the digests is not
  touched by tracing.
- A panic in the second writing withdraws places and nothing else: the
  digests, the verdict and every finding stand; the traces made before it
  are kept; the walk traces nothing more on that image (its state is not
  trusted after the unwind), so the image's remaining wanted units have no
  trace and their findings no `where` (counted:
  `verify.traces.panicked`, §7.2, and not in `verify.traces.unstable`).
- A call whose callee takes its function from a set (`digest.md` §8.1, "The form of a callee") has
  the mark of the callee's name also before its flags, which say whether the arguments can add
  to the set. So the site of a callee that got a path is the name and not the call (WP-973).
- A content-keyed unit and the order unit have the first mark only.
- A nominee unit (`digest-kinds.md` §11.12) is traced at its declaration.
- An operand unit (`digest.md` §2.4) is traced as its parent's stream
  is, with the parent's numbering: its first mark at its parent's
  place, then a mark at each operand's expression where the operand
  begins, so the site of a `derived_changed` of an operand unit is the
  operand that differs, in each image, with `what` naming the entity
  each side's operand refers to (`DeclRefExpr … refers to lib::make(lib::X)`
  and `… refers to make<lib::X>(lib::X)`). That is the report's detail
  of an operand unit: which operand is gone or binds another entity.
- A site-9 entry of an operand unit (`digest.md` §2.4, a written name
  no stream walked; WP-156 fix round 3) has a mark of its own where the
  entry begins, node `written name`, at the name's location as written
  (the start of its entry in Kiln's written-reference table, `name_lo`;
  in a macro expansion, the outermost expansion's). The site of a
  `derived_changed` whose first difference is in such an entry is that
  name in each image, and `what` names the entity each side's entry
  refers to when it is a unit (`refers to lib::X`). A mark is one
  location: the name's end is not given. `<order>`'s operand unit has
  these marks as well (its first mark has no place; the order unit
  itself still has the first mark only).
- The location of a node inside a macro expansion is that of the outermost
  expansion (as for a group's file, `digest.md` §11).
- Tracing changes no byte of any stream: with and without it, `digests` are
  the same, and every unit of every pair test's sources has a trace whose
  stream hashes to its digest. `crates/slip_digest/tests/trace.rs` asserts
  both.

**The site of a difference.** For a `changed` or `derived_changed` finding
whose `pre` and `post` are both present, take the trace of the unit with
that digest in each image, and let `d` be the first offset at which the
two streams differ (the length of the shorter if one is a prefix of the
other). In each trace the site is the last mark whose offset is at most
`d`:

```
Where := pre:  Site, post: Site
Site  := file: bytes, line: uv, column: uv      of the mark; empty, 0, 0 if it has none
         node: str                               the mark's `node`
         what: str                               below
```

`what` is `refers to <name>` when `d` lies inside a `RefAt` of that trace,
with the name of the entity the reference is to in that image (its key in
64 hexadecimal digits if it has no unit there); else empty. So a call that
now reaches another function reads, on the two sides, `CallExpr … refers
to lib::f(long)` and `CallExpr … refers to app::f(int)`.

The last mark at or before `d` is the node the walk was writing, or one it
had just finished: a difference in a count or a flag that the enclosing
node writes after its children is reported at the last child. That is one
node off and in the right line or the next; it is what a list of marks can
say without recording where each node ends ("Open questions").

**Other findings.**

| Finding | `where` |
|---|---|
| `changed`, `derived_changed` with `pre` or `post` absent (several units of the key differ) | both sites from the units' first marks (below), `what` empty |
| `removed` | `pre`: the unit's first mark; `post`: the empty site |
| `derived_only_pre` | as `removed`: the derived unit's first mark, which is where its pattern is (its place, below) |
| `derived_only_post` | as `added` |
| `changed` of §4 step 4 (declared in one image, derived in the other) | the first mark of the declared unit in its image, and in the other image the first mark of the derived unit (where the template's pattern is); `what` empty |
| `added` | `post`: the unit's first mark, with `what` carrying any `Output::namespace_openings` (WP-143 F3: `add an owned opening \`namespace <name> {}\` before the directives`) or `Output::namespace_parts` (WP-141: `does not name …`) note for the unit, cut to 4096 bytes; `pre`: the empty site |
| `indeterminate`, `derived_indeterminate`, `side_effect_unplaced` | in each image that has an indeterminate unit of the key: the unit's first mark, with `what` every cause of the key as the walk prints it (`unsupported ExprKind/CXXReflectExpr`, `collision`, `pending stmt`), first cause first, joined by `; ` (`Output::all_causes`, `digest.md` §10, WP-341), cut to 4096 bytes; the empty site in the other |

For `changed` findings on a unit with an `Output::namespace_openings` or `Output::namespace_parts` note (such as a namespace alias in A4), `where.post.what` carries that note as well (appended after `; ` if `what` is already non-empty, cut to 4096 bytes).

The empty site is an empty `file`, line and column 0, an empty `node` and
an empty `what`. A unit's first mark is the mark at offset 0. Where an
image has several units of the key, the one with the smallest digest is
taken.

A unit's **place**, the location of its first mark, is that of the first
declaration of its chain, in chain order, that the source wrote. A
declaration the front end made, by instantiation or implicitly, has no
place of its own and is skipped, also when it comes first in the chain:
an explicit specialisation `template <> int pick<int>()` in `pick_int.h`
whose chain begins with the declaration Kiln instantiated from the
template in `pick.h` has its place in `pick_int.h`. When no declaration
of the chain is written (a derived unit, an implicit member), the place
is that of the first declaration of the chain that has a location, which
for an implicit instantiation is where its pattern is (the row for step 4
above), and for a class template's explicit instantiation that is the
first to name the specialisation is the directive, where the front end
makes the declaration (`crates/slip_digest/tests/trace.rs`,
`s6_1_place_of_an_explicit_instantiation`).
This is not the finding's `file` (§6): that is the unit's group, the file
of the entity's first declaration including one Kiln made
(`digest.md` §11), and the two differ for such a specialisation
(`file` `pick.h`, place `pick_int.h:1`). Localisation reads the place
from the chain and not from `file`.

**When they are made.** The pre-image's names, traces and causes are taken
while the parse of step 4 is in memory, after the comparison (which needs
no syntax tree) has said which keys are wanted (the traced keys, `traced`
below, which add the keys step 5's blame reads, WP-287, plus the first
`locate` `only_pre` keys of `one_sided_derived`). Step 6 takes the post
names, traces and causes from the live post unit of step 1. It uses the
same subject mapping, rules, tokens and active existing openings. The
trace walk takes detail `all` and names, selects the requested keys and
checks G3 (§5.3). On a `verified` verdict with `only_post` keys among
the first `locate` entries it traces just those keys. A failed G3 then
omits their post names and sites. With `locate` 0 no finding or one-sided
entry has a name.

**Interface.**

```rust
// slip_digest::trace
pub struct Mark  { pub offset: u64, pub node: &'static str, pub file: Vec<u8>, pub line: u64, pub column: u64 }
pub struct RefAt { pub offset: u64, pub len: u64, pub key: Digest }
pub struct Trace { pub key: Digest, pub digest: Digest, pub stream: Vec<u8>, pub marks: Vec<Mark>, pub refs: Vec<RefAt>,
                   pub sections: Vec<(&'static str, u64)> } // a substitution unit's sections (digest.md §2.5); trace only, not hashed, no mark
pub struct Traced { pub output: Output, pub traces: Vec<Trace>, pub panicked: bool } // traces sorted by (key, digest)
/// `output` is `digest(input, options)`, byte for byte; `traces` has one
/// entry per unit whose key is in `keys` (sorted, no duplicates).
pub fn trace(input: &Input<'_>, options: &Options<'_>, keys: &[Digest]) -> Traced;

// slip_cli::locate
/// What localisation needs from one image, taken while its parse is in memory.
pub struct Side { /* the `tu` digest; names, causes and traces of the wanted keys */ }
impl Side { pub fn tu(&self) -> &Digest; pub fn unstable(&self) -> u64; pub fn panicked(&self) -> bool; }
/// One walk of `input` under `rules` for the keys of the findings to localise.
pub fn take(input: &Input<'_>, rules: &RuleTable, keys: &[Digest]) -> Side;
/// The keys of the first `locate` findings, sorted, no duplicates.
pub fn wanted(findings: &[Finding], locate: usize) -> Vec<Digest>;
/// The keys both images trace (WP-287): `wanted` over the first `limit` of the
/// comparison's findings and, when `locate` is not 0, the keys of the first
/// `BLAME_KEYS` (256) `changed` and `derived_changed` findings with `pre` and `post`.
pub fn traced(findings: &[Finding], limit: usize, locate: usize) -> Vec<Digest>;
/// The field of a finding (§4 step 5 "Blame"): `no_pair`, `untraced`,
/// `declared_and_derived`, a section name or a mark's node.
pub fn field(f: &Finding, pre: Option<&Side>, post: Option<&Side>) -> &'static str;
/// Fills `name` and `location` of the first `locate` findings; changes no other field.
pub fn fill(findings: &mut [Finding], locate: usize, pre: Option<&Side>, post: &Side);
/// `verify.traces.unstable` and `verify.traces.panicked` (§7.2) of the two sides.
pub fn unplaced(pre: Option<&Side>, post: &Side) -> (u64, u64);
```

`pre` is `None` when step 4's parse was not reached with a finding to
localise; it cannot be, for a verdict with findings, and `fill` then
takes every name from the post-image.

## 7. The run

A run of the verify phase is over a plan, a round, an image, a `Declared`
and a selection of the plan's observers (`spec/exec.md` §8.7). Each
selected observer ends in one **state**:

| State | When |
|---|---|
| `verified` | its shard of this run is `ok` and has the verdict `verified`, and its map shard is `ok` |
| `unchanged` | it got no job (§5.5); or, with rules, Rule U holds of it (§5.5); not in M1 |
| `mismatch` | its shard is `ok` and has the verdict `mismatch`, and its map shard is `ok` |
| `not_parsed` | its shard is `diagnosed` or `rejected`, and its map shard is `ok`: the post-image does not parse where the pre-image did |
| `unverifiable` | its shard is `ok` and has the verdict `unverifiable`, whatever its map shard is |
| `never_parsed` | its shard is `diagnosed` or `rejected`, and its map shard is absent or not `ok`: nothing is known to have changed |
| `failed` | anything else: a shard of status `failed`, no shard, an `ok` shard without a verdict, a shard that is not this run's; a `verified` or `mismatch` verdict whose map shard is absent or not `ok` (the pre shard it compared against is not the one the store has now); a shard of another observer or round, or a verdict under rules other than the run's (`Report::add`, §7.3) |

A `verified` or `mismatch` verdict is believed only against the map shard
whose content id it names as its `pre`: "its map shard" in the rows above
is that shard, compared by id (§9.3).

**This run's shard.** The shard of an observer is read from the store and
is this run's if its content id is the `shard` of the observer's last
`Job` entry in the run's record (`spec/model.md` §9). A shard another run
left, or put there since, is not read as a result of this one.

The run has the verdict:

- **verified**: at least one observer was selected, and every selected
  observer is `verified` or `unchanged`, with none of the exceptions below;
- **not verified**: some observer is `mismatch` or `not_parsed`; or,
  without a namespace rule, step 2r accepted a changed string literal in
  some `verified` or `mismatch` observer (§7.4 `strings_changed`,
  WP-285: it is accepted by outcome, never strictly), or an observer used
  a whole-entity change (§7.4 `declared_entity`);
- **incomplete**: neither of those. A run over no observer is incomplete:
  nothing was checked.

Two conditions over all observers are added to this verdict by M2:
agreement between observers when there are rules (§9.3), and the spelled
entities when the image is an overlay with obligations (§10.3). A run
with no rule and no obligation is judged by the three lines above alone,
and in a run whose rules are not empty an observer is `unchanged` only
by Rule U (§5.5), after its job ran.

A run that was interrupted has no verdict and no report.

A `mismatch` whose findings are all `indeterminate` or
`derived_indeterminate` says that Slip could not digest something, not
that the edit changed it. The report counts those observers apart
(`indeterminate_only`); the state, the run's verdict and the exit status
are the same either way, because an indeterminate unit is different from
every unit (`digest.md` §10).

### 7.1 The report

The report is a JSON document (`spec/model.md` §4), written where
`--report` says; the text on standard output says the same in fewer words.
The members and lines below are M1's and are all that a run with a tree
image and no rule has; §9.4 and §10.5 list those M2 adds, each present
only when it applies.

```
{
  "report": "slip.verify.v1",
  "plan": <id>, "round": <n>,
  "declared": <id of the DECL container>, "rules": <rules_id>,
  "image": [ { "subject": <path>, "post": <path> }, … ],
  "limit": <n>, "locate": <n>,
  "verdict": "verified" | "not_verified" | "incomplete",
  "observers": { "plan": <n>, "selected": <n>,
                 "verified": <n>, "unchanged": <n>, "mismatch": <n>, "not_parsed": <n>,
                 "unverifiable": <n>, "never_parsed": <n>, "failed": <n>,
                 "indeterminate_only": <n>, "verified_by_outcome": <n> },
  "findings": { "total": <n>, "listed": <n>, "groups": [ <FindingGroup>, … ] },
  "not_verified": [ { "observer": <id>, "main": <path>, "state": <state>, "message": <str>,
                      "findings": <n>, "indeterminate": <n>, "listed": <n>,
                      "nominations": <n> /* only when not 0; WP-250 */,
                      "not_waived": [ <NotWaived>, … ] /* only when not empty; WP-279 */,
                      "classes": [ { "class": <str>, "keys": <n> }, … ] /* only when not empty; WP-287 */,
                      "overlay_read": <bool> /* only when known; WP-287 */ }, … ],
  "exemptions": [ { "list": "changed" | "created" | "removed", "key": <id>, "observers": <n> }, … ],
  "names_changed": { "total": <n>, "listed": [ <NameNote>, … ] },     only with a note
  "strings": { "changed": <n>, "markers": <n>, "listed": [ <StringNote>, … ] },   only with a string note (WP-188)
  "unmarked_invalid": { "observers": <n>, "declarations": <n> },      only when > 0 (WP-136)
  "verified_by_outcome": [ <ByOutcome>, … ],                         only when not empty (WP-342)
  "causes": [ { "cause": <str or null>, "groups": <n>, "observers": <n>,
                "pre_equals_post": <n> }, … ],                        only with an indeterminate group (WP-279)
  "not_waived": [ { "rule": <str>, "cause": <str>, "kind": <str>,
                    "observers": <n>, "keys": <n> }, … ],              only when not empty (WP-279)
  "classes": [ { "class": <str>, "observers": <n>, "keys": <n> }, … ],  only when not empty (WP-287)
  "overlay_read": [ { "state": <state>, "read": <n>, "not_read": <n> }, … ],  only with an overlay (WP-287)
  "identical": { "unchanged": <n>, "rule_matched": <n>,              Rule U (§5.5): only when one of
                 "verify.unchanged.walks_differ": <n>,                the first two is not 0
                 "walks_differ": [ <main path>, … ] },
  "one_sided_derived": { "only_pre": <n>, "only_post": <n>,           only when only_pre > 0 or
                         "listed": [ <OneSidedDerived>, … ] },        only_post > 0 or listed non-empty
  "run": <path of the run record>
}

OneSidedDerived := { "side": "only_pre" | "only_post", "key": <id>, "name": <str>,
                     "file": <path>,
                     "site": { "file": <path>, "line": <n>, "column": <n> } | null,
                     "observers": <n>,
                     "first": <main file of the first of them in plan order> }

NotWaived    := { "rule": <str>, "cause": <str>, "kind": <str>, "keys": <n> }

ByOutcome    := { "observer": <id>, "main": <path>, "keys": <n>,
                  "waived": [ { "cause": <str>, "kind": <str>, "keys": <n> }, … ],
                  "templates": [ { "name": <str>, "keys": <n> }, … ], "templates_more": <n>,
                  "nominations": [ { "removed": <id>, "added": <id>, "file": <path>,
                                     "line": <n>, "column": <n>, "witnesses": 0 }, … ] /* only when nonempty */ }

FindingGroup := { "kind": <FindingKind by name>, "key": <id>, "name": <str>,
                  "observers": <n>, "first": <main file of the first of them in plan order>,
                  "file": <path>, "pre": <id or null>, "post": <id or null>,
                  "where": <Where of spec/model.md §10, or null>,
                  "cause": <str or null> /* indeterminate, derived_indeterminate and side_effect_unplaced only; WP-279 */,
                  "field": <str> /* only when its shard names one; WP-287 */,
                  "reason": <str> /* only when its shard names one; WP-287 */ }

NameNote     := { "key": <id>, "name": <str>, "file": <path>, "observers": <n>,
                  "first": <main file of the first of them in plan order> }

StringNote   := { "key": <id>, "name": <str>, "file": <path>, "count": <n>,
                  "observers": <n>, "first": <main file of the first of them in plan order> }
```

- Ids are 64 hexadecimal digits; paths and names are rendered as
  `spec/model.md` §10 renders bytes and strings.
- `findings.total` is the sum of the verdicts' `total`; `listed` the
  number of findings the verdicts hold. A **group** is the listed findings
  of one `(kind, key)`; `observers` counts the observers that list it.
  `file`, `pre`, `post`, `name` and `where` are those of the first
  observer, in plan order, whose finding has a `name` that is not empty,
  else of the first. Groups are sorted by `(rank, name, key)`, with the
  rank of §6.
- `not_verified` lists, in plan order, every selected observer that is
  neither `verified` nor `unchanged`: its state; the verdict's `reason`
  (`unverifiable`), the shard's message (`not_parsed`, `never_parsed`,
  `failed`; empty if there is no shard; for a shard the report refuses
  as not this run's, §7 and §9.3, the reason it refuses it, never the
  shard's own message: `spec/landed/verify/WP-121.md` §4; for a shard the
  state table refuses, §7, the reason it refuses it, such as an `ok` shard
  without a verdict, counters that disagree with the verdict, a verdict
  against another map shard: `spec/landed/verify/WP-114.md` §5) or the
  empty string (`mismatch`);
  and for a `mismatch` the verdict's `total`, how many of them are
  `indeterminate` or `derived_indeterminate` (from the counters of §7.2)
  and how many the verdict lists; three zeros otherwise; and, only when
  not 0, `nominations`: how many are differences on a nomination
  (counter `verify.findings.nominations`; WP-250), still counted in
  `findings`, and only when not 0, `nominations_clear`: how many of them
  are dropped nominations Kiln's witnesses clear (counter
  `verify.findings.nominations_clear`; WP-255). An observer is `indeterminate_only` when `findings` equals
  `indeterminate`.
- `verified_by_outcome` (WP-342, §4 step 5): `observers.verified_by_outcome`
  counts the `mismatch` observers whose shard has a `by_outcome` section,
  and those that the records of a fresh name decide (`decided_by`:
  `fresh_name`; WP-948, `spec/landed/verify/WP-948.md` §4);
  the member lists them in plan order with the section. They stay in
  `mismatch` and `not_verified` and count in `indeterminate_only` only
  when all their findings are indeterminate as defined above. They
  never count in `verified`. Each accepted written directive is listed at
  its physical post-image line and column under its subject path, with
  zero witnesses. This list is independent of `limit` and `locate`.
  The run checks the pairs, matched defaults, accepted sites and total
  kind by kind as specified in R1 (§4 step 5). The pairs must also agree
  with the listed keys and sides, and with the nomination and clear
  totals with no witnesses or gaps. The counter `verify.outcome.waived`
  must equal the section's `keys` and is absent without the section.
  Any disagreement makes the observer `failed` (§7).
- `cause`, `causes` and `not_waived` (WP-279, §4 step 5 "Causes" and
  "What was not waived"): an `indeterminate` or `derived_indeterminate`
  group has `cause`, the cause the shard of its shown finding (the one
  whose `file` and `name` the group gives) names for it, `null` when the
  shard's `causes` section does not name one. `causes` has one row per
  cause of those groups, `null` included (the residue no walk names is
  counted, never folded into another row): how many groups, how many
  observers list a finding of the cause, and how many of the groups have
  `pre` equal to `post`; sorted by `groups` descending, then by cause
  (`null` first). A refused observer's `not_verified` entry has its
  shard's `not_waived`, and the run's `not_waived` sums them by `(rule,
  cause, kind)`, in that order: `observers` counts the observers, `keys`
  adds their `keys`. None of them reaches a state, a count or the
  verdict.
- `field`, `reason`, `classes` and `overlay_read` (WP-287, §4 step 5
  "Blame"): a group has `field` and `reason` when the `blame` section of
  the shard of its shown finding names them for that finding (`reason`
  for a kept attempt only). `classes` has one row per class of the
  `blame` sections, by class: `observers` counts the observers whose
  section has it, `keys` adds their findings of it (listed or not); a
  `not_verified` entry has its own shard's classes. `overlay_read` says,
  per state of §7 in the table's order (a state with no such observer
  left out), how many observers' graded image read a file of the overlay
  and how many did not: an image read one when one of its shard's
  `inputs` is a file of the overlay by path, or, when the run was given
  file identities (device and file number, as for `unchanged`), has the
  identity of one. A verify shard is the graded image of
  an observer with one; an `unchanged` observer's is its map shard. An
  observer whose shard has no `inputs` is counted in neither. A
  `not_verified` entry has the observer's own `overlay_read`. Present
  only in a run with an overlay. None of them reaches a state, a count or
  the verdict.
- `exemptions` has one entry for every key of every list of `Declared`,
  in the order `changed`, `created`, `removed` and then by key, with the
  number of observers whose verdict has the key in `used`. Changed rows
  include `scope` (`whole_entity` or `site`). Text includes
  `declared <scope> <key>`. Site acceptance appears in section 49,
  so it does not increment the whole-entity use count. A verdict's
  `used` does not say which list a key was used from, so a key in two
  lists has the same number in both entries ("Open questions"). An entry
  with 0 observers had no whole-unit use.
- `names_changed` (WP-112, §4.4): present only when an observer's
  shard has a note. `total` is the number of distinct keys noted by the
  `verified` and `mismatch` shards of the run (a key noted by ten
  observers is one); `listed` the first 100 by `(name, key)`, each with
  the name and file of the first observer in plan order that noted it
  and the number of observers that did. A run with no note has no member
  and no line: its report is M1's.
- `--strict-names` (WP-112): each note of a `verified` or `mismatch`
  shard is a finding of kind `names_changed`, which no exemption
  prevents. The observer is `mismatch` (so the run is `not_verified`),
  its `findings` and `listed` in `not_verified` count the notes, and
  each noted key is a group of kind `names_changed` after every other
  kind (its `pre`, `post` and `where` are `null`). Without the option
  nothing a note says reaches a state, a count or the verdict.
- `strings` and `--strict-strings` (WP-188, §4.4): `strings` is present only
  when an observer's shard has an accepted entry with `strings > 0`. `changed`
  is the number of distinct keys, `markers` is the sum of each key's greatest
  observed `strings` count (counting changed string sites/literals rather than
  individual markers within one literal; a literal with two markers contributes
  `1`, while keeping the JSON field name `markers`), and `listed` is the first
  100 by `(name, key)`.
  For accepted changed pattern literals with the deferred proof, the
  optional `deferred` array has one row per such command in plan order.
  Each gives the plan `index`, `main`, `count` of those sites, and the
  `unwitnessed` subset with no concrete decay in this command. The job
  emits the corresponding nonzero counters `verify.relaxed.deferred_strings`
  and `verify.relaxed.unwitnessed_strings` only after the whole pair
  passes. They equal the number of string sites recorded in `changed`
  and of those with no row. A shard where they do not is not believed.
  The array is per command; the residue is per run (§9.3), so a site
  counted here is residue only if no other command instantiates it.
  Text notes say `observer deferred
  to instantiations` and, for a nonempty subset, `accepted with no
  instantiation observed`. Nothing is added to other reports.
  Text output prints `note: stringised argument changed <file> <name> (<n>)`
  (at most 100, then `note: stringised argument changed: <n> more`). Under
  `--strict-strings`, each accepted pair with `strings > 0` of a `verified` or
  `mismatch` shard is a finding of kind `strings_changed`, ranked with
  `names_changed`, turning the observer into `mismatch` and the run into
  `not_verified`.
- `one_sided_derived` (`model.md` §8, section 68): present only when
  `only_pre > 0`, `only_post > 0`, or at least one accepted compared shard
  carries section 68 (`one_sided_derived`). `only_pre` and `only_post` sum
  `Verdict.only_pre` and `Verdict.only_post` across accepted compared
  shards. `listed` folds section 68 entries across those shards by
  `(side, key)`, sorted by `(side, file, name, key)`: `observers` counts
  the shards carrying the entry, `first` is the earliest observer's main
  file in plan order, and `name`, `file` and `site` (`null` when both
  `site_file` is empty and `line` is 0) come from the earliest observer
  with a non-empty `name`, else the earliest observer (independent of
  shard arrival order). Report-only: none of it reaches a state, a count
  or the verdict.

The text, on standard output:

```
plan <plan id>
round <n>
declared <id> rules <rules_id>
image identity                                   or one line `image <subject> => <post>` per root map
selected <n> of <observers of the plan>
observer <state> <n>                             one line per state in the order of the table, zeros included
mismatch indeterminate_only <n>
mismatch verified_by_outcome <n>                 WP-342: counted apart from `observer verified`
decided by records: <n>, of which fresh_name: <readers> readers, <keys> keys    only when <n> > 0 (WP-948)
finding <kind> <key, first 16 digits> observers <n> <name>          at most 100 groups, in report order
                                                 (under --strict-names, `finding names_changed …`
                                                 and its `first` line, after the other groups)
  first <main file>
  cause <cause>                                  an indeterminate group with a cause (WP-279)
  field <field>                                  a group with a field (WP-287)
  reason <reason>                                a group with a reason (WP-287)
  says <sentence>                                for derived_only_pre and derived_only_post only
                                                 (WP-155; spec/landed/verify/WP-155.md §3)
  pre  <file>:<line>:<column> <node> <what>      the two `where` lines only if it has one;
  post <file>:<line>:<column> <node> <what>      a site with an empty file prints `-`
findings <total> total, <listed> listed, <groups> group(s)
cause <cause or -> groups <n> observers <n> pre_equals_post <n>    each row of `causes` (WP-279)
not_waived <rule> <cause> <kind> observers <n> keys <n>             each entry of `not_waived` (WP-279)
class <class> observers <n> keys <n>             each row of `classes` (WP-287)
overlay_read <state> read <n> not_read <n>       each row of `overlay_read` (WP-287)
exemption <list> <key, first 16 digits> observers <n>
note: name-derived string changed: <name> @ <file>   per noted key, at most 100, in report order
note: <n> more (see the report)                  when more than 100
defect: unmarked invalid declarations: <decls> in <observers> observer(s)   only when > 0 (WP-136)
verified_by_outcome <main file> keys <n>         per tier observer, at most 100, then `verified_by_outcome: <n> more`
  waived <cause> <kind> <n>                      each of its section's waived entries
  template <n> <name>                            each listed template, then `  templates: <n> more`
  decided by records: fresh_name                 an observer without the section (WP-948)
nomination <main file> <file>:<line>:<column> witnesses 0    every accepted directive, uncapped
one_sided_derived <only_pre|only_post> <key, first 16 digits> observers <n> <name>   at most 100 groups, in report order (when `one_sided_derived` is present)
  first <main file>
  at <file>:<line>:<column>                      first-mark site (or `at <file>` when line is 0 or site absent)
one_sided_derived: <n> more                      when more than 100 groups
one_sided_derived: <pre> only_pre, <post> only_post, <groups> group(s)
wall <seconds, three decimals>
peak_rss <bytes> <main file>                     as `parse` prints it (spec/exec.md §8.2)
run <path of the run record>
report <path>                                    if --report was given
verdict verified | not verified | incomplete
```

After it, on standard error, one line per entry of `not_verified`, at
most 100 and then `slip: and <n> more (see the report)`:
`slip: <state>: <main file>: <first line of the message>`, the message of
a `mismatch` being `<findings> finding(s), <indeterminate> indeterminate`.

In the text and on standard error, every path and every string taken from
a shard (names, `node` and `what`, messages, reasons) is written as its
characters, except that each byte that is not UTF-8, each byte below
0x20, 0x7f, the backslash, and each byte of a C1 control character
(U+0080 to U+009F) is written `\xNN` (two lower-case hexadecimal
digits). So no path or name can write a line (`verdict verified`) or a
control sequence, and a `\` always starts an escape. The JSON report is
not escaped this way: its strings are JSON strings.

### 7.2 Counters

Counters of a verify shard, added to those of the parse and of
`digest.md` §12 for step 1's walk:

| Counter | Meaning |
|---|---|
| `verify.groups.differing` | groups of `G` (§4.1); 0 when the sums were equal |
| `verify.findings` | findings (`total`) |
| `verify.findings.changed`, `.removed`, `.added`, `.indeterminate`, `.derived_changed`, `.derived_indeterminate`, `.derived_only_pre`, `.derived_only_post`, `.side_effect_unplaced` | findings of each kind, all nine always present when there is a verdict |
| `verify.derived.only_pre`, `verify.derived.only_post` | derived keys counted by §4 step 3: one-sided and not marked |
| `verify.derived.only_pre.emitted`, `verify.derived.only_post.emitted` | one-sided derived keys that step 3 found marked (WP-155): the findings `derived_only_pre` and `derived_only_post`, as the two counters by kind; present with every verdict |
| `verify.exemptions.used` | exemptions that prevented a finding |
| `verify.reparsed` | logical requests for pre-image detail (§5.2 step 4), 0 or 1. This is independent of the cache, the number of overlay loading retries and `locate`. The run record (§9 of `spec/model.md`) counts actual front-end calls |
| `verify.traces.unstable` | units wanted for localisation whose stream, written again, did not hash to their digest (§6.1; the traced keys, which include the keys step 5's blame reads, WP-287); present only when not 0 |
| `verify.traces.panicked` | images (0, 1 or 2) whose second writing for localisation panicked: places withdrawn there, verdict and findings kept (§6.1); a defect of the walk to report; present only when not 0 |
| `verify.invalid.unmarked.pre` | the pre-image `ok` map shard's `digest.invalid.unmarked` count (`digest.md` §12, WP-136): carried into the verify shard so `Report` flags unmarked invalid declarations on either side; present only when not 0 |
| `verify.ownership.made`, `.fixed`, `.lists`, `.bytes`, `.clipped`, `.unkeyable` | ownership record counts for section 35 (`model.md` §8.9, WP-150): `Made` entries, `Fixed` entries, blob ids, summed encoded blob bytes, `Fixed` display names clipped to at most 4096 bytes, and unkeyable entries (`Made` with `post: None` plus `Fixed` with `as: unkeyable`); all six emitted on every `ok` verify shard under a non-empty rule table, absent when rules are empty |
| `verify.ownership.cmdline_skipped_groups` | read-only skipped conditional groups whose condition (or an earlier branch) read a command-line `-D` definition, a `-U` undefine that ended a definition, or a macro derived under one, and were not already refused by rule (2) (§2.1 limit (iii), section 47, WP-180 limit (iii) option (c)): informational; emitted on an `ok` verify shard under a non-empty rule table only when not 0, and summed in `ownership.counters` when not 0 |
| `verify.ownership.skipped_includes`, `.skipped_include_macros`, `.skipped_include_refused_observers`, `.skipped_include_unread_files` | the skipped inclusions of read-only files that name an owned or rebuilt file or a macro, summed over the observers; of these, those of a macro; the observers that one refuses, each once; and the read-only files other skipped inclusions name and no observer of the run read (`spec/landed/verify/WP-242.md`). Counters of the report, not of a shard; each only when not 0 |
| `verify.ownership.cmdline_once_guard_skips` | guard and once skips (`SkippedGuard`, `SkippedOnce`) of read-only files, in any context, whose inclusion row's Kiln provenance (`Inclusion::provenance`) has `CMDLINE`: a command-line `-D`, a `-U` or a forced include decided the skip, through the guard definition or the `#pragma once`/`#import` that marked the file (Kiln WP-3963/3971), other than the row rule (2) refused with (§2.1 limit (iii), WP-247 fix round 1): they do **not** make `<order>` indeterminate (a forced include is what CMake's precompiled header is). A skip a predefine alone decided (`PREDEFINE`) is not counted; a skip whose flag the dependency's build passes too is (Slip sees one build). Emitted on an `ok` verify shard under a non-empty rule table only when not 0, summed in `ownership.counters` when not 0, and noted in the text report |
| `verify.outcome.waived` | keys the `by_outcome` section waives (§4 step 5, WP-342): the verdict's `total`; present only with the section |
| `verify.findings.nominations` | findings that are a `removed`, `added` or `changed` difference on a key whose every unit is a using-directive or a namespace alias, by Kiln's key kind (`slip_digest` `Output::nomination_keys`; the pre-image's for `removed`, the post-image's for `added`, both and of one kind for `changed`), WP-250: counted independently of §4 step 5 R1; only when not 0 |
| `verify.findings.recorded_part_differs` | of the `indeterminate` and `derived_indeterminate` findings, listed or not, those whose recorded part differs, or of which one image alone has an emitted unit (§4 step 3, WP-609): the publication gate rejects their reader; only when not 0 |
| `verify.findings.nominations_clear` | of `verify.findings.nominations`, the findings of dropped nominations (§4 step 5 R1: a removed and added using-directive pair of one scope and nominee whose post-image reading is not whole, §2.1, `Output::namespace_parts`, or a `changed` using-directive), when Kiln's answer for every post-image directive of the key is exact with no witness reaching a moved declaration (an owned entity whose key a rule made; Kiln `spec/ast.md` §18.16.7, `slip_digest` `Output::nomination_witnesses`), WP-255, and the `changed` aliases R1 accepts, one each: the publication gate does not reject a reader whose only definite findings (`migrate.md` §8) these are; only when not 0 |
| `verify.findings.nomination_excluded.moved_parent` | findings in otherwise matching pairs whose enclosing namespace itself moved (WP-492), only when nonzero |
| `verify.findings.nominations_witnessed` | of the findings of dropped nominations, those whose post-image directives have witnesses reaching a moved declaration, WP-255; only when not 0 |
| `verify.findings.nomination_gap.<reason>` | of the findings of dropped nominations, those whose post-image directives Kiln cannot answer exactly, by each reason of its gaps (`not_using_directive`, `not_recorded`, `unrecorded_source`, `incomplete_routes`, `fail_closed_path`, `no_route_evidence`, `dependent_name`, `unresolved_name`, `unkeyable`, `implicit_lookup`, `unrecorded_candidates`), WP-255; only when not 0 |
| `verify.findings.consequence` | of a `mismatch`'s `derived_changed` findings, the expected consequences of declared changes: a specialisation's definition that holds a declared site, compared holed at it and aligned, that Rule S did not accept (§4.5, §7.4 `consequence`, WP-288, WP-291); a label, read by no verdict, no tier and no gate; only when not 0 |
| `verify.sites.accepted` | of a `mismatch`'s `changed` and `derived_changed` findings, those Rule S accepted by outcome (§4.5, WP-291); only when not 0 |
| `verify.sites.refused.<reason>` | the units holding a declared site that Rule S did not accept, by reason: `unmappable_place`, `carried_place`, `holed_differs`, `derived_differs`, `unaligned`, `out_of_bounds`, `indeterminate`, `mispaired`, `tree`, `no_node`, `dependent`, `under_dependent`, `pack`, `generic_lambda`, `budget`, `one_side`, `one_sided_specialisation`, `not_definition`, `not_specialisation`, `no_tree`, `no_site` (§4.5); only when not 0 |
| `verify.sites.pack_unplaced` | paired direct holders and specialisations refused for a pack with incomplete ownership on either image (§4.5), counted once per pair and omitted when zero |
| `verify.outcome.consequence_only` | 1 on a `mismatch` with a `verify.findings.consequence` whose other findings the tier of §4 step 5 would waive (or that has none), WP-288; a label, the observer stays where §4 put it; only when not 0 |
| `verify.outcome.refused.r1` … `.r5`, `verify.outcome.refused.inputs` | 1 on a `mismatch` that is not `verified-by-outcome`, named by the first rule that fails (§4 step 5), `inputs` when findings and walks disagree; present only then. Summed over a run they are the reasons files stay out of the tier |
| `verify.outcome.equal_undecided` | of a `mismatch` that is not `verified-by-outcome`, those of its undecided keys that have the same units, causes and unrecorded choices in both images, when nothing else speaks against it apart from cleared nominations (`spec/landed/migrate/WP-794.md` §1) and, in a walk with ladders, the rows of section 56 (`spec/landed/migrate/WP-799.md`); present only then. No verdict and no tier reads it: a migration with ladders may ask the compiler about such an observer |
| `verify.relaxed.accepted`, `.patterns`, `.strings`, `.refused` | step 2r counts (§4 step 2r, WP-187): pairs accepted, accepted pairs with changed set sites, accepted pairs with changed string sites, and pairs where both units had a `RelaxedUnit` yet step 2r refused; each emitted only when not 0 |
| `verify.strings.qualified_name` | without a namespace rule, the pre-image's string sites with a mark whose claim's pre range is exactly the name of a reference written qualified (`::f`, `n::f`) and does not hold (§4.4, WP-285): the reason `string_qualified_name` of §7.4; only when not 0 |
| `verify.relaxed.sets_only`, `.gained`, `.lost` | `changed` rows marked sets-only (§4 step 2r, WP-875); of those, the rows with an element that only the post-image has in a set that the classes refuse, and with one that only the pre-image has. Each emitted only when not 0 |
| `verify.relaxed.assertion_pairs` | assertion pairs (§4 step 2r, WP-877): a `removed` and an `added` row that are one `static_assert`. Emitted only when not 0 |
| `verify.relaxed.assertion_pairs_refused.alike`, `.units`, `.operands`, `.step` | classes refused because a member site with two keys is no pair, by the first condition that fails. Each is also in `verify.relaxed.refused.site`. Emitted only when not 0 |
| `verify.relaxed.refused.digest`, `.keep`, `.site`, `.no_unit` | why step 2r refused (WP-875): unequal relaxed digests or numbers of sites; first a set with `keep`; first another site, or a derived pair that only the classes refuse. These three and `.sets_only` add up to `.refused`. `.no_unit` counts pairs of one unit each where an image has no `RelaxedUnit` for the pair, and is not in `.refused`; it counts only if one of the images has a `RelaxedUnit` at all. Each emitted only when not 0 |
| `verify.relaxed.found_differs` | the keys in `Comparison::found_differs` (§4 step 2r, WP-908, WP-937), of derived rows and of members of class instances keyed by their content: something that an instantiation found may differ. Emitted when not 0, and as 0 with `verify.outcome.equal_undecided` or section 56: a shard without it does not say 0, and equal code accepts only a reader whose shard does |
| `verify.relaxed.attempts_accepted`, `.attempts_unproven` | keys of failed substitution attempts whose units differ (§4 step 3, WP-345): accepted through the selection they fed, and kept as a finding because their places prove nothing or a unit of their holders differs; each emitted only when not 0 |
| `verify.outcome_digest.literal_table` | 1 if the shard has an outcome digest and the front end had the table of the literals that builtin macros made on both sides (`spec/landed/migrate/WP-982.md` §1); else it is not there. It says that no component `spelled_text` of the digest has a place in it. Read by the migration's judge alone |

A shard without a verdict has none of them; a shard with a verdict has
`verify.findings` and the nine by kind always (the job writes them with
every verdict), and one without any of them is not believed: the
observer is `failed`, "the shard has no counter <name>" (§7, WP-114).
The counters by kind are what
`indeterminate_only` (§7) is computed from: a verdict lists only its first
`limit` findings.

### 7.3 Interface

`slip_verify::run`, pure and part of the trusted base: the states, the
run's verdict and the report are what a person reads as "verified".

```rust
pub enum State { Verified, Unchanged, Mismatch, NotParsed, Unverifiable, NeverParsed, Failed }
impl State { pub const ALL: [State; 7]; pub fn name(self) -> &'static str; }

/// §7: `verify` is this run's shard of the observer (None: there is none, or
/// it is not this run's); `map` its map shard as the run reads it, status and
/// content id (None: absent; unusable: there and not a valid map shard of the
/// observer; §9.3, §9.5 `MapShard`).
pub fn state(verify: Option<&Shard>, map: Option<MapShard>) -> State;

/// Re-exported: `slip_model::result::RunVerdict` (spec/edits.md §8.5), the
/// one type, `Verified = 0, NotVerified = 1, Incomplete = 2`.
pub use slip_model::result::RunVerdict;
impl RunVerdict { pub const ALL: [RunVerdict; 3]; pub fn name(self) -> &'static str; }
pub fn run_verdict(states: &[State]) -> RunVerdict;

pub struct Header { pub plan: Digest, pub round: u64, pub declared: Digest, pub rules: Digest,
                    pub image: Vec<(Vec<u8>, Vec<u8>)>, pub limit: u64, pub locate: u64,
                    pub plan_observers: u64, pub run: Vec<u8> }
pub struct Report { /* … */ }
impl Report {
    pub fn new(header: Header, declared: &Declared) -> Report;
    /// `add_at` at the next position (the number of calls so far): for a caller
    /// that adds every selected observer in plan order (M1's `slip verify`).
    pub fn add(&mut self, observer: &Digest, main: &[u8], verify: Option<&Shard>, map: Option<MapShard>);
    /// One call per selected observer, `position` its index in the plan, in any
    /// order: nothing the report holds depends on the order of the calls. Panics if
    /// `position` is not below `plan_observers`, or it or the observer was added
    /// before: a defect of the caller, which would let one observer stand for another.
    pub fn add_at(&mut self, position: u64, observer: &Digest, main: &[u8],
                  verify: Option<&Shard>, map: Option<MapShard>);
    pub fn verdict(&self) -> RunVerdict;
    pub fn states(&self) -> [u64; 7];
    pub fn to_json(&self) -> slip_model::json::Value;
    /// §7.1 from `plan` to `exemption`: the caller adds `wall`, `peak_rss`,
    /// `run`, `report` and prints `verdict_line()` last.
    pub fn to_text(&self) -> String;
    pub fn verdict_line(&self) -> &'static str;
    /// The lines for standard error (§7.1), each ending in a newline: one per
    /// entry of `not_verified`, at most 100, then `slip: and <n> more (see
    /// the report)` if there are more.
    pub fn error_lines(&self) -> String;
}
```

`add` refuses a shard that is not this observer's result in this run: a
shard whose `observer` is not `observer`, whose `round` is not the
header's, or whose verdict's `rules` is not the header's `rules` (and
what §9.3 adds) makes the observer `failed`. So does a shard the state
table refuses (§7's `failed` row). Every refusal says why: the observer's
message (§7.1 `not_verified`, and its line on standard error) is the
reason, in the order checked (`spec/landed/verify/WP-121.md` §4,
`spec/landed/verify/WP-114.md` §5). Only an observer with no shard has the
empty message.

`add` keeps the findings of a shard and drops the shard; a report over
4000 observers of 64 findings each holds a quarter of a million findings.

### 7.4 Acceptance

`Report::acceptance` (WP-284, `slip_verify::run::acceptance`, trusted
base) is the one acceptance result every consumer reads: `slip rename`,
`slip check` (the script form), `apply` through the stored result
(`edits.md` §8.5), and the migration (§10.5, whose verdicts are a
projection of it with the migration's own reasons added). No consumer
decides a tier of its own, and none passes a policy: accepted by outcome
is the acceptance; `strict` and `by_outcome` are labels of an accepted
observer, counted apart, never a requirement. The result is computed
from the fields the report holds; an observer's state (§7) and the run's
verdict (`Report::verdict`) do not change (the verdict's own rule for a
changed string literal without a namespace rule is §7's).

Per observer, in plan order, a **tier** with its **reasons**:

- `by_outcome`: the observer is in the outcome set: a `mismatch` in the
  tier of §4 step 5, or an observer whose unwitnessed pattern sites the
  closed world waives (§9.3), both as `outcome_observers` gives them (none
  when the comparison requested the closed world and it is not complete).
  In a rename of one entity, also a `mismatch` that the front end's records
  of the two names decide (WP-948; `spec/landed/verify/WP-948.md`).
- `by_outcome` also: a `verified` observer in which, without a namespace
  rule, step 2r accepted a changed string literal (§4.4; WP-285), with the
  reason `strings_changed`.
- A `verified` observer that used a whole-entity change is also
  `by_outcome` with reason `declared_entity`, subject to the same
  pattern residue check.
- `strict`: `verified` or `unchanged`, no unwitnessed pattern site (C1: an
  unwitnessed site is never strict; a waived one is `by_outcome`, an
  unwaived one `not_accepted` with `pattern_residue`), and, without a
  namespace rule, no changed string literal accepted. No whole-entity
  change was used.
- `not_accepted`: every other observer.

The reasons, a closed list, each once, in this order: `finding` (kind,
n: the findings by kind of a `mismatch` outside the tier, its
`derived_changed` less its consequences), `consequence` (n, only: below),
`notes` (n:
strict findings from notes, `--strict-names`, `--strict-strings`),
`tier_rule` (the rule of `verify.outcome.refused.<rule>`, §7.2),
`coverage` (the state, for `not_parsed`, `unverifiable`, `never_parsed`,
`failed`), `residue` (the observer read a residue file, §10.2: no other
reason then), `strings_changed` (n: without a namespace rule, the changed
string literals step 2r accepted in the observer, the sum of
`Accepted.strings`; listed in every tier, and it keeps the observer from
`strict`), `declared_site` and `declared_entity` (n: below), `string_qualified_name` (sites: of a `not_accepted` observer
without a namespace rule, `verify.strings.qualified_name`, §7.2: string
sites kept strict because a mark is the name of a qualified reference, which
G-str does not accept, §4.4; the findings they cause are listed under
`finding` as well), `pattern_residue` (sites: unwaived unwitnessed pattern
sites); then the reasons that bar the run and leave the tier as the
comparison gave it: `stale` (rule, §9.2), `spelling` (obligation: the
first observer in plan order that failed it, §10.3) and
`ownership_pending` (§9.3: only when the declaration has a namespace
rule).

**Why a changed string is never strict** (WP-285). G-str (§4.4) proves that
the only difference at the site is the spelling of a name whose change is
declared, inside a string the source writes as "the spelling of this
argument". It does not prove that no program reads that string: with
`#define REG(fn) (fn, register_fn(#fn, &fn))` a registry keyed by the
stringized name and a later `lookup("old_name")` change behaviour, and no
comparison sees it (§8). Under a namespace rule the migration's own tiers
and reports decide (the string notes are listed as before, nothing else
changes). Without one the observer is accepted by outcome with the reason
`strings_changed`, and the run's strict verdict is not `verified` (§7: a
`strings_changed` observer makes `Report::verdict` `not_verified`, as an
unwitnessed pattern site does), so the run is accepted by outcome, every
changed literal listed (`rename` and `check` print the `note: stringised
argument changed` lines after the `tier` and `identical:` lines). A run
with a `string_qualified_name` observer prints one line after them,
`note: stringised qualified name refused: sites <n>, observers <n>`, and the
JSON report's `not_verified` entry of such an observer has
`string_qualified_name` (its sites).

The **run** tier: `strict` when the verdict is `verified`; else
`by_outcome` when no observer is `not_accepted` and no run reason
applies; else `not_accepted`. The run reasons, a closed list in this
order (`RunReason` of `edits.md` §8.5):

| Reason | When |
|---|---|
| `no_observer` | no observer is `strict` or `by_outcome` (C4: a run whose every observer is `by_outcome` has one) |
| `partial` | fewer observers selected than the plan has |
| `stale` | a stale pair (§9.2) |
| `spelling` | an obligation did not pass (§10.3) |
| `kept_rejected` | a kept key the run rejects (§9.2) |
| `ownership_conflict` | an ownership conflict or unkeyable entry (§9.6) |
| `ownership_pending` | the declaration has a namespace rule and an observer's ownership is pending (§9.3) |
| `pattern_premise_incomplete` | the closed world is not complete, and the comparison requested it or some changed site, a set site or a string site that a pattern defers (§4.4), has `CHANGED_OWNED` (C3: needed only beside such a site or a site the closed world waives; a transform does not request it) |
| `pattern_residue` | an unwaived unwitnessed pattern site; or, when the comparison did not request the closed world (it does not attribute its sites to observers), any unwitnessed site |

A `strict` run may list a reason (`partial`, `pattern_residue`): the
strict verdict is `Report::verdict`'s, and the stored result keeps its
own rows for them (`edits.md` §8.5). Nothing here widens what R1 to R5
accept: the outcome set is §4 step 5's, and the closed-world waiver
§9.3's.

**`consequence`** (WP-288, keyed to the site by WP-291; design
`verify-general-acceptance` §5.3). A determinate `derived_changed`
finding on key D is an expected consequence of a declared change when
Rule S (§4.5) finds D a specialisation's definition holding a declared
site on both images, its comparison holed at the sites is aligned
(nothing differs outside them), and the rule still does not accept it:
the place fails condition 4, or the budget is spent. A difference
outside the hole (`holed_differs`, `derived_differs`) or a comparison
that was refused is never labelled. Such findings are counted
(`verify.findings.consequence`, §7.2) and listed as
`consequence { n, only }` instead of `finding { derived_changed }`;
`only` is true when no other reason but `tier_rule` applies to the
observer (no other finding, determinate or not, no `notes`,
`strings_changed`, `declared_entity`, `string_qualified_name`, `stale`, `spelling`,
`ownership_pending` or `pattern_residue`; it is settled once all of
them are known) and the tier would waive every finding that is
not a consequence (`verify.outcome.consequence_only`).
It is a **label**: it never accepts. No exemption reaches a derived key
(§4 step 3 is unchanged), the observer stays `not_accepted`, the result
stays where §4 and §7 put it, and `permits` (`edits.md` §8.5) is false.
A `derived_changed` that is not a consequence keeps `finding`. The
build and the tests judge the candidate (`edits.md` §8.6). Because the
label is keyed to the site, an undeclared change beside a declared
site in the same body is a difference outside the hole: its finding
keeps `finding`, and the observer is not `only`.

**`declared_entity`** (WP-470) counts the observer's `used` keys in
whole-entity `changed` as `n`. A key also in another list counts once,
since `used` does not distinguish the lists. The reason can lower a
strict tier but can never clear a finding. The comparison state stays
the same. The strict verdict of `slip verify` is `not_verified` (exit 1)
and the report gives the separate `outcome_verdict` (§9.3). Only a run
that meets the other acceptance conditions gets `verified_by_outcome`.

**`declared_site`** (n: WP-291): Rule S accepted `n` `changed` or `derived_changed`
findings of the observer (`verify.sites.accepted`, §4.5). Listed only
for an observer in the outcome set; the observer is `by_outcome`, never
`strict`.

`rename` and `check` print one line after `verify:`:

```
tier <run>: strict <n>, by_outcome <n>, not_accepted <n>[; run reasons <reason> …][; limits open_configuration <n>]
```

then the `decided by records:` line of §7.1, when there is one,

and, only when some observer has a `consequence`, three more:

```
not accepted: <n> observer(s)
  <n> with differences only in entities holding a declared change (build and tests judge)
  <n> with other differences
```

the first count over `not_accepted` observers whose reasons are
`consequence` with `only` (and `tier_rule`), the second over the others.

**Limits** (WP-290). Beside the tiers and reasons, `Acceptance.limits`
lists, in plan order, what the run knowingly does not check and does
not hold against acceptance. One kind today: `open_configuration`, an
observer whose shard has section 44 when the declaration has no
namespace rule (§9.3), with its position, observer, main file and the
section (causes, opener). A limit is no reason: it changes no tier, and
no option makes it one. The tier line ends with `; limits
open_configuration <n>` when there is one; the JSON acceptance has
`limits` (each `{ "limit", "position", "observer", "main", "causes",
"file", "line", "column" }`) only then, so a run without one prints and
renders as before.

```rust
pub enum Tier { Strict, ByOutcome, NotAccepted }
pub enum Reason { Finding { kind: FindingKind, n: u64 }, Consequence { n: u64, only: bool },
                  DeclaredSite { n: u64 },
                  Notes { n: u64 }, TierRule { rule: String },
                  Coverage { state: State }, Residue, Stale { rule: u64 }, Spelling { obligation: u64 },
                  OwnershipPending, PatternResidue { sites: u64 }, StringsChanged { n: u64 },
                  StringQualifiedName { sites: u64 } }
pub struct ObserverAcceptance { pub position: u64, pub observer: Digest, pub main: Vec<u8>,
                                pub state: State, pub tier: Tier, pub reasons: Vec<Reason> }
pub enum Limit { OpenConfiguration { position: u64, observer: Digest, main: Vec<u8>,
                                    pending: slip_model::ownership::Pending } }
pub struct Acceptance { pub run: Tier, pub observers: Vec<ObserverAcceptance>,
                        pub reasons: Vec<RunReason>, pub limits: Vec<Limit> }
impl Acceptance {
    pub fn counts(&self) -> [u64; 3];          // per tier, in Tier's order
    pub fn mismatch_by_outcome(&self) -> u64;  // the result's tally.by_outcome
    pub fn tier_line(&self) -> String;
    pub fn consequence_line(&self) -> Option<String>;
    pub fn to_json(&self) -> slip_model::json::Value;
}
impl Report { pub fn acceptance(&self) -> Acceptance; pub fn limits(&self) -> Vec<Limit>; }
pub fn ownership_pending_blocks(declared: &Declared) -> bool;  // slip_verify::run: any namespace rule
```

## 8. What this does not show

- **What a reference to a namespace names in addition** (WP-141, WP-143). A
  rule that moves owned members into a namespace a dependency opens
  makes every reference to that namespace name both. The run shows that
  every key a pre-image reference named is still named whole in a
  strictly verified observer. The outcome tier also allows the listed
  partial readings of §4 step 5 R1. Its claim covers the lookups in
  that observer. It does not show that a
  lookup in code it did not analyse (or in a dependent template not
  instantiated here) is unchanged by what a reference names in addition
  (the surplus, T1 and T2); no edit could keep that. The report gives
  an informational count per rule of those owned references, summed
  over observers (`verified` and `mismatch`, §9.4, `surplus`), without
  changing the verdict. And a using-directive
  written inside the moved namespace moves with it like any owned
  member: that it no longer nominates into the part the rule leaves is
  the rule's consequence, not a finding (`digest.md` §3.4, "the same
  enclosing namespace entity"; `tests/rules/views/a3-f4-edit-b`).

- **A block-scope declaration at the old namespace or the new one**
  (WP-602). A using-directive or a namespace alias at block scope refers to
  its namespace as one entity (`digest-kinds.md` §2.4), and under the rule the
  old namespace and the one it moves to have one key. The image can hold both:
  a member stays, the old one is left empty, or a dependency opens it. A
  declaration that names the one where it should name the other has no finding
  of its own. What it names is a means; a reference found through it that
  changed is a finding wherever the lookup is recorded. A run may keep the old
  name for the members that stay or take the new one for those that moved, and
  it writes no second directive in a block. A namespace that is neither is a
  finding. At namespace scope the declaration must name each part that holds
  something (`digest.md` §3.4).
  (`a_block_scope_directive_may_name_either_half_of_a_split_namespace`,
  `a_use_of_an_alias_left_at_a_split_namespace_is_compared`.)

  The operator that a local class's explicitly defaulted comparison picks is
  such a reference, though no text names it. If it is found through the
  directive and the directive names the other of the two, the comparison can
  pick another operator. The unit of the comparison's body is then
  `derived_changed` (WP-611, `digest.md` §2.2), and no run publishes the
  image. This holds for each comparison, `==`, `!=`, `<` and the others, and
  `<=>`, also one synthesised from `==` and `<`.
  (`a_directive_at_the_other_half_that_rebinds_a_defaulted_comparison_is_rejected`,
  `a_directive_at_the_other_half_that_rebinds_any_defaulted_comparison_is_rejected`,
  `a_directive_that_leaves_what_leads_to_an_operator_is_rejected`,
  `a_directive_left_at_the_old_namespace_does_not_rebind_a_defaulted_comparison`.)

- **A block-scope directive into a namespace that a dependency also opens**
  (WP-602). A lost move, never a wrong result. A read-only header that opens
  the destination namespace keeps its part there, so that namespace has two
  keys in the image: the rule's, which is the old name's, for the part that
  moved, and its own for the dependency's part. A using-directive or a
  namespace alias at block scope writes one reference, the own key. The
  original wrote the old name's key. When the edit redirects such a
  declaration to the destination, its function is `changed` although the
  image is right, also when nothing is found through the declaration.
  Neither tier accepts it. At namespace scope the declaration's unit has
  alternates for this (`digest.md` §3.4); a function's unit has none.

  What is lost is more than the function. The ordinary loop and site ladders
  freeze each compile command that sees it, with everything the command would
  have moved. When it is defined in a header, that is every command that
  includes the header and the dependency's. A run whose loop has no such
  fallback, as the judged search has none, publishes nothing at all because
  of one such function. WP-613 is to cure this. A directive in a lambda in a
  type costs its user the same way.
  (`lost_move_*` in `migrate_run/block_scope_names.rs`,
  `known_lost_right_programs_with_a_directive_into_an_opened_namespace`,
  `wp611_known_loss_a_directive_into_a_namespace_that_a_dependency_opens`,
  `rules/views/b1-block-scope`.)

- **A failed lookup in a namespace that a dependency also opens** (WP-753). A
  right image is refused if a failed substitution looks a name up in the
  namespaces of a class that moves and a read-only file opens its destination,
  whatever that file declares there (`digest.md` §2.5), unless §4 step 3 shows
  the selection unchanged. Since WP-609 the ordinary mode does not publish such
  an image either, unless the row is indeterminate and what is recorded of it is
  the same. Many wrong images are refused for this reason only, so a rule that
  accepts the right ones must tell them apart (`slip_cli` `verify` and
  `migrate_run`, `failed_lookup`).

- **A function that is indeterminate for another reason** (WP-602), such as
  one with an array of variable bound (`VariableArray`). Verify answers
  `not_verified` for a right image and a wrong one alike. Its block-scope
  declarations are still compared, each in a nominee unit
  (`digest-kinds.md` §11.12), and one that names another entity is
  `changed`, but for the closures of the next entry. What else is found in the
  function has no finding that decides: an operator picked through the other
  half of a split namespace leaves the `indeterminate` rows alone, as the right
  image does. The publication gate (`migrate.md`) rejects such a row only if
  the recorded part differs (§4 step 3, WP-609); WP-644 is to record the bound.
  A run with site
  ladders publishes neither image, because verify does not accept the reader
  (WP-571).
  (`a_block_scope_declaration_of_an_indeterminate_function_has_a_finding`,
  `an_operator_rebound_beside_an_array_of_variable_bound_is_indeterminate_only`.)
  Where the edit rebinds an operator in the bound itself, the bound can become
  a constant. The function is then determinate in the image, and the nominee
  unit it had before is `removed`.
  (`a_directive_that_rebinds_an_array_bound_is_rejected`.)

- **A block-scope declaration in a closure that no deciding unit holds**
  (WP-602). Known wrong results; the images were accepted, or published,
  before WP-602 too.

  A closure in a type at namespace scope, or in a base or a member's type of a
  local class, has no nominee unit when its unit's stream does not meet it
  (`digest-kinds.md` §11.12). Verify answers `not_verified` for the right image
  and for one whose directive names another namespace, and no finding is on the
  directive. When the closure is called through the type, the wrong image can
  return another value. The gate on findings rejects a `derived_changed` row,
  and an `indeterminate` one whose recorded part differs (WP-609). In a base or
  a member's type of a local class the wrong image can have neither.

  Two assertions of one namespace that differ at most inside their lambdas have
  one key for both. Their nominee units collide and are `indeterminate`, in the
  right image as in the wrong one.
  (`known_wrong_a_directive_in_some_closures_is_not_told_from_the_right_one`, for
  both.)

  What a run publishes depends on its mode, and on which namespace moves.

  - *The ordinary mode*, when the namespace that holds the closure moves: the
    declaration in it is not edited, and finds the destination's `sys` or `E`
    in place of the one it found before. For a closure in a type at namespace
    scope and for the two assertions a row says that something changed, and
    since WP-609 the gate refuses the image. For a closure in a base or a
    member's type of a local class no finding says so, and the wrong image is
    published, as before WP-602. So is one for a closure that a type only
    measures, where no value depends on the declaration.
    (`a_moved_closure_with_a_changed_row_is_refused`. That the other two modes
    withhold the last two is `a_moved_closure_of_a_local_class_is_withheld` and
    `a_moved_closure_a_type_measures_is_withheld`.)
    When instead the namespace that the directive names moves, the ordinary
    mode leaves the tests' programs as they are.
  - *Site ladders* publish none of these wrong images. For a using-directive,
    as in the tests' programs, a ladder run publishes nothing when verify does
    not accept a reader (WP-571). That is not a finding: the right images are
    withheld for the same reason, a known loss, and nothing names the
    directive. For a `using enum`, and for some uses of an alias or a
    using-declaration, the run rejects the step and the program stays as it is,
    as before WP-571.
  - *The judged engine* (`--judged-control`) publishes none of the tests'
    programs, right or wrong, whichever namespace moves. It stops with
    `rejected`, because it needs an accepted verdict for every reader too.
    (`the_engine_withholds_an_undecided_*`.) In three programs the closure is
    in the key of a member that would move. The plan refuses that edit, and the
    run ends with the unchanged source, `base_verified`
    (`the_engine_keeps_the_source_when_an_undecided_closure_is_in_a_key_that_would_move`).
  (`a_directive_in_a_closure_of_a_type_is_withheld_right_or_wrong`,
  `a_directive_in_a_closure_measured_by_a_type_is_withheld_right_or_wrong`,
  `a_directive_in_a_repeated_assertion_is_withheld_right_or_wrong`.)

  A member using-declaration of a local class is compared by its shadow units.
  In a lambda the shadows are no units, and nothing else holds what the
  declaration names. An image where it names another base is `verified` while
  nothing uses the declaration, and does the same. A defaulted comparison that
  uses it has a unit for its body, which is `derived_changed` (WP-611).
  (`a_member_using_declaration_in_a_lambda_that_changes_a_defaulted_comparison_is_rejected`.)

- **A lambda in the dependent qualifier of a block-scope using-declaration**
  (WP-602), such as `using sys::V<T, [] { return 1; }()>::m;`. A loss. The
  qualifier is written (`digest-kinds.md` §2.4), but the function's numbering
  of its local types does not find the closure in it (`undeclared_local`,
  `digest.md` §4.3). So the function and its nominee unit are `indeterminate`,
  and the right image is `not_verified`. Before WP-602 nothing was written and
  the right image was `verified`, as was the wrong one. The ordinary mode still
  publishes the right image; site ladders withhold it, because verify does not
  accept the reader (WP-571).
  (`a_lambda_in_a_dependent_qualifier_leaves_the_function_indeterminate`,
  `lost_move_a_lambda_in_a_dependent_qualifier_is_not_published`.)

- **Which namespaces declare an entity with C language linkage** (WP-220
  fix round 4, design 220r2 §1). A C-linkage entity is a member of every
  namespace one of its declarations is in ([dcl.link]), and qualified
  lookup finds it only there ([namespace.qual]); its key has no namespace
  (`c_linkage`), so a run does not show where its declarations lie, in
  either direction:
  - a C-linkage entity the plan **keeps**, never accepted, in one of two
    ways by the line that names it:
    - a **`kept`** line: refused by `slip declare` (status 1, `Refused`:
      "its key holds no namespace (C language linkage)", §2.3), so no
      container is written and nothing is verified
      (`unobserved_v19_c_linkage_kept`);
    - a **`stayer`** line: taken by `slip declare`, which covers it with
      its own key; §9.2 finds that key `unfit`, so the run is
      `not_verified` (`kept unfit <key16> <name>`), the image right or
      wrong (re-check d V1; `unobserved_c_linkage_stayer_*`, the hook test
      `planner_c_linkage_stayer_is_rejected`);
  - a C-linkage entity the plan **moves** and the image leaves behind in
    the old namespace (or moves and the image declares elsewhere): not
    shown. §9.2 does not count a C-linkage entity in `direct`, so the
    image verifies (open item O1 of design 220r2).
  Both close when §9.2 counts a C-linkage entity's declarations one by
  one, each by the namespace chain of its own semantic context, and its
  digest holds the set of namespaces that declare it (the C-linkage
  package, design 220r2 §1). It depends on Kiln joining `extern "C"`
  declarations of one function in two namespaces into one chain, each
  keeping its own context (`slip_kiln` `tests/written.rs`,
  `c_linkage_function_in_two_namespaces_is_one_chain`).
- **Names Kiln did not record, under `verified-by-outcome`** (WP-342, §4
  step 5). The tier proves behaviour within the observer, not names: a
  lookup inside a substitution that Kiln counts in an account
  (`unaccounted`), withholds behind a diverged mark, never keys, or misses a
  row for, may bind otherwise, and no rule of the tier sees it unless it
  changes a program unit or an emitted entity. A moved lookup of that kind
  that forces an instantiation clang rejects and Kiln does not is accepted
  by the tier (the limit "one front end", widened); `corpus migrate`'s clang
  judge is the backstop on the corpus, and counts any such file as `wrong`
  (`harness.md` §6.6). The tier weakens nothing beyond the translation unit:
  substitution units are a log of this observer's substitutions, not a
  model of the template. A cause hidden inside a hashed value (a type, a
  key, a discriminator, a memoised part) is recorded as its first cause
  only (WP-341's limit), so R3 reads what the walk records. Stage 2
  (WP-350) waives Kiln's spec-row miss only where Kiln frames it as a
  discarded substitution with no key: such a frame forms no
  specialisation, and its only product is its outcome, which a program
  unit records (design note §4.5 (a)); the names it looked up are not
  claimed. A miss
  in a real instantiation, a key-less frame, a repeat of a committed key
  or an unknown frame, and any miss `<order>` owes, keeps the observer out
  (`crates/slip_verify/tests/outcome.rs`, the `s4_step5_stage2_` tests).
- **Only analysed observers.** A configuration that is not in a database,
  a branch of `#if` no observer takes, and a template nothing instantiates
  are not verified. The coverage report says which
  ([03](../docs/design/03-equivalence.md) §9). A run over a selection
  (`--only`, `--limit`) says `verified` of the selection; its report gives
  the two numbers.
- **Definition-context found sets accepted by G-pat (`pattern_accepted`, WP-189).**
  Where step 2r accepts a template pattern whose definition-context lookup set
  differed under a used namespace rule (§4 step 2r), `sel` proves that every
  specialisation instantiated in any observer of the run selected the same
  entity (or built-in) with the same C++20 rewritten/reversed flags and binary
  fold slot, and the cross-observer witness fold (§9.3) requires every changed
  set site to have at least one witnessed selection row somewhere in the run
  (otherwise `pattern_unwitnessed` residue). Under the closed-world premise
  a changed owned pattern with no witnessed site can pass at the outcome
  tier (§9.3). Every distinct accepted G-pat
  pattern key emits a per-key **`pattern_accepted`** note in the verify report
  (§9.4: all keys in JSON `"patterns"."notes"`, up to 100 `note:
  pattern_accepted:` lines in text) so a reader can inspect every template to
  which this limit applies. It does **not** show that a hypothetical
  instantiation outside the run for which an existing overload in the
  destination namespace becomes a better match (a gained element the edit
  did not create, `scoped = 5`: e.g. an existing destination overload
  beating the old callee, `notes/m4-trusted-base-gaps.md` §3.4 "Limit of
  condition 2") would bind identically. The hiding form of that limit
  (an existing destination member that hides an enclosing namespace's
  members after the move, `scoped = 1` lost) is inside it only when the
  hider itself is gained, `scoped = 5`: a differing `scoped = 1` element
  passes only when none of the hider's declarations is in the set of the
  image that has the element (WP-189 FR6). So an existing destination
  hider that the pre-image already reaches, through a global
  `using namespace acme;` say, is refused (`changed`): nothing is gained,
  and an instantiation outside the run would bind to the hider after the
  move and to the global before (re-check e N-E1, `dest-hider-global-dir`:
  `g(1)` 1 before, 4 after). Likewise a source hider the post-image still
  reaches through a global using-directive or using-declaration (WE1:
  `g(1)` 4 before, 1 after) is refused, in the main file too. A **gained mover** is not inside this
  limit (WP-189 FR4): a mover the post-image's set holds and the pre-image's
  lacks, at a site whose context moved (the edit declares the mover before
  the template instead of after, or adds it), is `scoped = 2` in the
  post-image and is refused (`changed`) outside the main file, since an
  instantiation outside the run with an argument that converts to the
  mover's parameter type gains it (`fr4_gained_mover`), the mirror of the
  lost mover. A mover is told by ownership and mapping, not by its key
  changing (WP-189 FR5, re-check d WA-d1): an owned `extern "C"` function
  or variable keeps its key across the rule and is a mover all the same;
  an element with C language linkage whose declarations lie in more than
  one namespace, or that is not owned yet is declared in a file that is
  not read-only, never passes (`digest.md` §8.1). A **lost mover** is not inside this limit (WP-189 FR3): a
  mover the pre-image's set held and the post-image's lacks, at a site whose
  context moved (an edit that declares the mover after the template instead
  of before), is `scoped = 2` in the pre-image and is refused (`changed`)
  outside the main file, since an instantiation outside the run with an
  argument that converts to the mover's parameter type and has no associated
  namespace in the destination loses it (`reorder_mover`). Non-moving members of the source
  namespace (read-only dependency members or owned-but-pinned/unmoved members)
  are **not** inside this limit: they receive `scoped = 3` (`digest.md` §8.1)
  and are refused (`changed`) whether or not the post-image has a hider (a
  hider does not stop ADL, nor a call whose argument converts to a parameter
  type, from reaching the lost member outside the run; WP-189 FR2 MF1, WA-H).
  Nor is a template whose own context does not move (a *stayer*: a read-only
  or pinned template of the source namespace) inside it: a mover its set held
  in the pre-image is `scoped = 4` (`digest.md` §8.1), and the pair is refused
  (`changed`), since an instantiation outside the run with an argument that
  converts to the mover's parameter type gets no ADL into the destination and
  loses the mover (WP-189 FR2 MF2, WA-S; `stayer-loses-mover`). The
  **main-file exemption** (§4 step 2r; WP-189 FR2 MF3, FR3, FR4) accepts a
  lost non-moving member, or a lost or gained mover, at a site written in the
  observer's main file because no other translation unit can instantiate that
  template. It is granted only when the front end's facts say no other unit
  can include or import the main file (not a header or header-unit compile,
  not a precompile, PCH emit or module-file write, not a module interface
  unit or partition, and a source extension on the path given and the real
  path; fail closed otherwise, WP-189 FR4). Its residual limit is exactly
  **a translation unit outside the run that `#include`s (or `-include`s)
  that `.cpp` file** (an observer in the run that does sees the site in an
  inclusion and is refused there): its instantiations are not in the run.
  Outside the run means outside the compile database, or in it but not
  selected (`--only`, `--limit`; WP-189 FR5, re-check d N-d2): the
  exemption is decided from the observer's own facts, never from the other
  entries of the database. "That file" is the file by identity, under any
  name: the check reads paths, not file identity, so a hard link `hl.cpp`
  to a header `foo.h`, compiled as `hl.cpp`, keeps the exemption, and a
  unit that includes `foo.h` is the same residual (refused when it is in
  the run; re-check d N-d1). A run's claim covers only the translation
  units in the run, so an includer outside the run is outside the claim:
  the residual is that claim's edge, not a gap in it (WP-189 FR5).
  Over-refusals, which fail closed (WP-189 FR5):
  - An owned C-linkage member that is already declared in the destination
    is never `existing`, because its key has no namespace. It is a mover
    (`scoped = 2`), so its gain is refused outside the main file. This is
    rare in migration-shaped code: it needs an `extern "C"` function of the
    old root that is also declared in the destination namespace (OR-fr5).
  - An enclosing namespace's member (`scoped = 1`) whose image that has it
    is not `clear` is refused in the main file too. That covers a
    using-declaration on the chain, or a hider in both images. The main-file
    exemption is only for movers and lost non-moving members.
  Only keys with an `exposed` changed site get the note (WP-189 FR2 N-d).
  Every changed set site is exposed: an operator expression where ISO C++
  (`[over.match.oper]/1`, `[temp.constr.op]`) guarantees no user-defined
  operator can be selected has no set site at all (`digest.md` §8.1; WP-189's
  `non_overloadable` and `constraint_spine` interims, which carried no
  exposure, were retired at Kiln pin `fba458ceb`).
- **Dependent tokens not witnessed in a matched unit** (WP-154). A
  declared `Token` (§2) excuses only the spelling of the dependent name
  at that post-image byte range, and is vouched in an observer only when
  every specialisation the front end records for its entry is witnessed
  by a matched unit, no pre-image specialisation vanished, and no unit
  writes an unexplained binding at the entry's location. An entry that is
  not instantiated (and not covered by another observer) or is
  outcome-only stays unverified and is reported as residue (`incomplete`
  in the tree form), never silently `verified`. Specialisations made
  only outside the run remain outside verification, like any template
  instantiation.
- **Stringised macro arguments read at run time** (WP-188; without a
  namespace rule WP-285: such an observer is accepted by outcome with
  `strings_changed`, never strict, §7.4). G-str (§4.4,
  `digest.md` §9) shows that outside the marked runs (including every separator
  next to or between marked runs), a stringised argument literal is
  byte-for-byte what it was, and inside each marked run the pre-image bytes
  were exactly one name denoting `K` while the post-image obligation ending at
  the run's end denotes `K` as C++ code in this observer (with any extra tokens
  in the post range checked on the substituted copy by `stream'`). For a call
  in a replacement list under a namespace rule (§10.2 rule 6) it shows instead
  that the name denotes, in each expansion, the function that it denoted there
  before. That can be another overload than `K`.
  It does **not** show that a program which reads the string's text at run time
  (a test matching a failure message, a registry keyed by `#x`) behaves as
  before. Every such unit is reported as a `strings_changed` note (and becomes
  a finding under `--strict-strings`). Known fail-closed coverage limits
  (reported as `changed`, never falsely verified): a name that is the whole
  expansion of an invocation nested in the argument, such as
  `ASSERT(F(legacy::f)())` with `#define F(x) x` (Kiln's file range for it is
  the invocation), a line splice directly before a token such as
  `acme::T \\\nacme::C` (without indentation after the splice), a span on
  `legacy::g` inside `::legacy::g`, a span over a full template-id
  `legacy::f<int>`, and a requalified macro body forwarded through `XSTR`.
- **One front end.** Both images are resolved by Kiln. An error Kiln makes
  the same way twice is invisible here; tiers T2 to T4 of
  [03](../docs/design/03-equivalence.md) §8 exist for that.
- **What is instantiated depends on the compiler modelled** (WP-155).
  Which candidates a call considers, and so which instantiations their
  substitutions make, is Kiln's at its compatibility level: Kiln defers
  a template candidate when a non-template candidate is a perfect match,
  as clang 22 does (`kiln/crates/kiln_sema/src/overload/defer.rs`), so
  such a candidate is not instantiated in Slip's parse, and is in clang
  19's. A program whose edit loses such a candidate verifies, and under
  clang 19 no longer runs the initialiser the candidate's substitution
  instantiated (WP-153 review, `zz153-q2`). The rule of §4 step 3 is as
  good as the match between the front end's compatibility level and the
  compiler of the compilation database.
- **The order of start-up** (WP-631). An earlier instantiation can also change
  the order in which instantiated variables are initialized; §4 step 1b does
  not look at that, and such an image can be accepted (WP-631).
- **Emitted, per translation unit** (WP-155). `derived_only_pre` says
  that this translation unit no longer instantiates an entity it emitted
  whether or not anything referred to it. Another translation unit of
  the program may still instantiate it, and the program may still run
  its initialiser: the finding can be one the program does not show.
  Which entities are marked is the walk's rule
  (`spec/landed/verify/WP-155.md` §1), not the code generator's: it marks
  more than Kiln's code generator emits where the AST does not say
  (a variable Kiln did not evaluate, a constant variable with constant
  destruction), and a class whose instantiation `dllexport` emits whole
  is not marked.
- **An instantiation observed by its symbol, or by order alone** (WP-609).
  A weak declaration whose assembler label spells the mangled name of an
  instantiated function that has no label itself sees whether one image instantiates it; two
  initialisers of implicitly instantiated specialisations can run in
  another order when one of them is instantiated earlier. The first is
  text no fact ties to the entity; the second order is unspecified
  ([basic.start.dynamic]). Neither is a finding.
- **Agreement between observers** is not shown by any one observer's
  verdict. §9 adds the check that shows it, for the observers of the run.
  What remains outside is the first point above: a declaration in a file
  that no observer of the run reads.
- **What a dependency declares where no observer looks.** Ownership is
  read from the declarations an observer has (§2.1). Where one observer
  of the run reads an entity as owned and moves it while another observer
  of the run reads it as a dependency's, §9.6 (WP-150) catches the
  disagreement. What remains outside is an owned declaration of an entity
  that the dependency declares only in a header that **no** observer of
  the run includes (S15), which is moved as owned while the dependency's
  binary keeps the old name. One more form of the same thing (§2.1, the
  two holes): a name a dependency macro makes by `##` (`#define
  DECL_INIT() void legacy_##init();`, invoked in owned code, S16), which
  is owned. WP-116's run-level check is to close the second only (§2.1).
  (A guard-skipped read-only inclusion of an owned header, S17
  direct-first, is addressed by §2.1, WP-180: per observer where a rule
  matches a key of the observer's translation unit, and at the run
  where none does, since the skipped group may hide the only key a rule
  would match (*a per-translation-unit deferral whose premise is made
  false by the very content it guards*, WP-180 fix round 4: the dropped
  causes are carried in section 44 and make the run not verified,
  §9.3). Both are subject to
  the named limits of §2.1 and §9.2: unparsed skipped bodies, residual
  WP-3728 limits (two-step skipped `#define` → later skipped `#include`
  in a read-only file, and C++20 `import` in a skipped group), a
  condition that reads a macro defined or left undefined by any
  build's command line or predefines (`-DDEP_BUILD`, `-D`, `-U`;
  observer-side `-D`/`-U` hits are counted in
  `verify.ownership.cmdline_skipped_groups` and noted per site, and a
  group is indeterminate where a skipped inclusion in it names an owned
  file or a macro (`spec/landed/verify/WP-242.md`); a `-D` that acts through a definition made in a
  governed group is a derived hit, and the count's under-counts are not
  seen), a
  read-only definition taken as present in the dependency's build
  wherever it is made, header units kept safe only by
  `UnitInfo/imports`, and the accepted over-refusals `skipped-d04` and
  `skipped-d04c`.)
- **What a generated includer hides** (the safe direction). A
  read-only file the build generates that includes owned code makes
  that code read-only for the observer (§2.1), unless the user
  declares it rebuilt. The report hints at it (§9.4).
- **What a rebuilt file will be.** `rebuilt` is the user's statement
  that every binary holding the file's names is compiled from source
  in the run. Slip cannot check it, does not run the generator, and
  does not compare a rebuilt file with what the generator makes of the
  post-image. A copy of a rebuilt header that a dependency was
  compiled against is shown only where an observer reads it (a
  read-only observer that includes the rebuilt file itself differs;
  one that includes a copy is stale for a rule that names the entity,
  and shows nothing under a namespace rule alone). Every run lists the
  entries it relied on.
- **Where the map parse looked, as far as Kiln's log shows it.** Guard
  N1 (§5.3) knows the places the map parse looked for a file and found
  none only from Kiln's lookup log and the command's own search
  directories: an absolute name, a toolchain directory Kiln's driver
  dropped and a module probe are not checked. Guard N2 knows the places
  the map parse found a file from the same log and from the files'
  first spellings: an absolute name found for a file first read through
  another spelling is not checked (§5.1, "What remains outside").
- **Sums are believed.** A group's `count`, `indeterminate` and `digest`
  are checked against its unit list only where there is one. A shard
  whose sums were not computed from its units (a defect of the walk, or a
  shard written by something else) can verify wrongly at §4.1 step 1.
  The walk that writes sums is as much trusted base as the comparison.
- **Text.** Strings, comments and anything else that spells a name without
  referring to it ([03](../docs/design/03-equivalence.md) §7 rows 14, 15).
- **Names in strings the toolchain resolves.** A name or a mangled name
  that the program spells as a string for the compiler's back end or the
  linker: an `asm` label (`int f() __asm__("_ZN6legacy1gEv");`), the
  target of an `alias`, `ifunc` or `weakref` attribute, a `symver`
  attribute, the text of a file-scope `asm` (`.symver`, `.globl`, `.set`
  directives). The string is the same in both images, and
  nothing in the translation unit looks it up (clang resolves an `alias`
  target only when it emits code: `-fsyntax-only` accepts one that names
  nothing), so the unit that holds it is the same too. A rename or a
  relocation of the entity the string names verifies, and the program
  then fails to link or binds another symbol. No row pins this: a `good`
  tree for such an edit would state that a wrong edit is correct. A name
  the front end does look up is not text and has its row:
  `__attribute__((cleanup(fn)))` (R14); `#pragma weak` and `#pragma
  redefine_extname`, whose identifier the front end resolves to the
  declaration it then gives the attribute (R23); and the values of
  `__func__` and `__PRETTY_FUNCTION__` (R12, N18, R21).
- **Name-derived strings passed on** (WP-112, §4.4). Where a unit only
  passes on `__func__`, `__PRETTY_FUNCTION__` or a
  `std::source_location`'s `function_name()`, its digest holds which
  string of which entity, not the bytes (`digest.md` §9). A change of the
  bytes (the declared rename; and anything else that changes what Kiln
  prints: a parameter type requalified, an alias respelled, a template
  parameter renamed) does not change the verdict; it is a note in the
  report, a finding only under `--strict-names`. A note does not say
  whether the rules account for the change (§4.4; "Open questions").
  The `line()` and `column()` of a passed-on `source_location` are
  neither verified nor noted: any edit above them moves them. The same
  holds for `__builtin_COLUMN()` and `__builtin_LINE()`: a column or line
  value that reaches run time is neither verified nor noted, whether it is
  passed on or tested there. One read at compile time is compared by the value
  the front end computes; inside a macro expansion that value can be wrong
  (WP-603.md §4).
  Strings read at compile time are verified by value.
- **Other languages and build files.** A name held in a file that is not
  a C++ translation unit of the run: a renamed `extern "C"` function
  called from `.c` files the run does not parse, a linker or version
  script, a `.def` export list, a symbol list in a build rule,
  `dlsym("f")` or `GetProcAddress` with the name as a string. These are
  outside both images. The rename verifies, and the binary no longer
  links, exports the name or finds it at run time. A transform that
  renames an entity with C language linkage, or one a binary exports,
  owes its user the list of such files to edit; Slip reads none of them.
- **Derived inputs.** A file the build generated from the subject lies
  in the build tree; unless it is under a root of the image it is the
  same file in both images (a rebuilt one is then frozen, §5.1): the
  edit's effect on it is not seen until it is generated again from the
  post-image, which Slip does not do. A generated file that includes a
  subject file by an absolute path trips G1 (§5.3) for every observer
  that reads it.
- **The command.** Both images are parsed with one command, up to the
  roots (§5.1). An edit to the build (a flag, a definition, an include
  path) is not an edit to the subject and is not verified. Nor is an edit
  to a response file: the plan expanded it when it was made
  (`spec/cdb.md` §4), so the observer's command holds the words it had
  then, in both images.
- **The environment and the clock.** `Command.env` is not applied
  (`spec/model.md` §8.4), and `__DATE__`, `__TIME__` and `__TIMESTAMP__`
  are those of one fixed instant in every parse. A program whose meaning
  depends on either is verified for that environment and that instant.
- **How a file is reached.** Under a tree image the path of a file is
  mapped back to the subject's wherever the front end spells it (§5.1),
  for the spelling the include directories give. A program that computes
  with a path spelled another way (through a symbolic link, or relative
  to a directory outside the roots that the two images reach
  differently) can show a `changed` that the edit did not cause: a false
  finding, never a false `verified`. The overlay image of M2 moves no
  file.

## 9. Agreement between observers

M2. Each observer is verified against its own pre-image. If one
declaration of a renamed entity is edited and another, in a file other
observers use, is not, each observer can verify (in one the entity has
its new name, in the other its old one and nothing to collide with), and
the program no longer links. The same happens if the edits never reach
an observer that declares the entity itself. Per-observer verdicts cannot
see it. The reducer could, but the reducer is not trusted. So the walk
reports, and the run checks, how each rule was used.

This section extends §7: §9.3 says what it adds to "this run's shard"
and to the run's verdict, §9.4 what it adds to the report. It changes no
state of §7 and no finding of §6; the order of findings by rank is as it
was.

### 9.1 Rule use and the binding

**Rule use.** A walk with a rule table that is not empty counts, for each
rule `r` (by its index in `Declared.rules`):

- `via(r)`: the entities whose own `(parent, kind, name, disc)`, parent
  and discriminator mapped, matched `r`, so that the rule gave them their
  key;
- `direct(r)`: the entities whose mapped key is the key `r` produces,
  `(r.to_parent, r.kind, r.to_name, r.disc)`, and whose own key no rule
  was applied to.

Entities are counted once each, declared or derived, whatever number of
declarations they have. An entity counted in `direct(r)` is one that
still is what `r` says was renamed. An entity whose name follows another
entity's mapped name (a specialisation, a member of an instantiation, a
decomposition) is counted by its own key only. A member of an
instantiation whose own key a rule `r` matches and maps to exactly the
key following its pattern gives (`digest.md` §3.4, WP-119) is in
`via(r)`, as the same entity is in a unit that does not instantiate its
class, and in no rule's `direct` (a rule was applied to its key); it is
not counted for the pattern member's rule. An entity with no key is
counted for no rule; an entity whose key is formed but carries a cause is
counted. At most one rule produces a key (§2.1, "One way to each key"),
so an entity no rule matched is in the `direct` of one rule at most. For
a rule of kind `namespace`
`direct` is §9.2's, and a third count, `kept_via`, is added there.

```
RuleUse := rules: digest            rules_id
           uses:  list<Use>         sorted by `rule`; only rules with a count not 0
           kept:  list<KeptUse>     WP-220 fix round 2: one per key of Declared.kept some entity has, strictly ascending by index
           named: list<Named>       WP-220 fix round 2: the entities the counts stand for; ascending (not strictly)
           named_more: uv × 3       per how (`direct`, `kept_via`, `kept_unfit`), the entities not listed
           created: list<CreatedImport>  optional non-empty tail (WP-512), strictly ascending in field order
CreatedImport := rule: uv, declaration: digest, shadow: digest, resolved: bool
Use     := rule: uv, via: uv, direct: uv, kept_via: uv
KeptUse := index: uv                index into Declared.kept
           held:  uv                entities with the key as their own, unmapped key, of a fit kind (§9.2)
           via:   uv                fit entities a rule reached (their own key, or a level of their namespace chain)
           unfit: uv                entities of a kind a kept line cannot name (§9.2); not all three 0
Named   := how:   How               direct | kept_via | kept_unfit
           rule:  uv                the rule whose count it is in; for kept_unfit, the index into Declared.kept
           key:   digest            the entity's mapped key (KeyId)
           keyed: bool              false when its key carries a cause (`-` in the text)
           name:  str               the entity's display name in the post-image (`digest.md` §11 names), at most 4096 bytes
```

`named` (WP-220 fix round 2) names the entities `direct`, `kept_via`
and `unfit` count, so a report says which entity was left behind or
moved, not only how many. One row per entity and count it is in (an
entity in the `direct` of two rules has two rows; two entities of one
key and name are two rows), ordered by `(how, rule, key, keyed, name)`;
at most 64 rows of one how, the rest counted in `named_more` (not 0 only
beside 64 rows of that how). An entity with no ownership row (a
using-shadow, or a declaration keyed by its content) gets a place only
after all others, and `digest.rule_use.unlisted_rowless.<rule>` counts
the unlisted ones of a rule's `direct` and `kept_via` when there are any
(WP-571): no plan moves such an entity by itself. The walk writes `named`
beside the counts it names (`slip_digest::rule_use::finish`); the reader
checks it agrees with them (§9.3).

```

Binding := overlay:  opt<digest>    content id of the OVLY container, for an image of the overlay form; absent for a tree
           declared: digest         content id of the DECL container the job was given
           pre:      uv             the round of the pre shard (§5.2 step 0)
```

```
RebuiltUse := relied:     list<uv>          indices into Declared.files.rebuilt; strictly ascending
              declares:   list<Declares>    strictly ascending by (file, rule)
              hints:      list<path>        strictly ascending; at most 16
              hints_more: uv
Declares   := file: path, rule: uv, mapped: uv, left: uv, left_kept: uv
```

Section **33, `rebuilt_use`** (WP-118), in an `ok` shard of phase
`verify` under a rule table that is not empty, when it is not empty.
For an entity the walk decided owned, let its *rebuilt entries* be the
entries covering a file that holds one of its declarations (its
expansion location or its name token's spelling) or lies on the
include chain of one, and its *rebuilt files* the rebuilt files one of
its declarations lies in. A rule **gave it its key** when it is in
that rule's `via`, when it is a member whose chain of namespaces the
rule mapped, or when it is a namespace whose unit in the owned view
counts the rule's `via`; a rule **produces the key it kept** when it
is in the rule's `direct` trace (a namespace's own included) or is a
member of a namespace left under the key the rule produces. `relied`
is every rebuilt entry of an entity a rule gave its key to, and of a
reference to a namespace written in a rebuilt file that a rule
mapped; `declares` has a row per rebuilt file and rule with the
number of entities a rule gave their key (`mapped`), that kept the
key it produces (`left`), and of those the ones in `Declared.kept`
and the namespaces (`left_kept`, not counted in `left`: a namespace is
never `left`, its members count by their own rows; WP-118 R6.4). `hints` are the files of §9.4's
hint. The reader's rows are `spec/landed/verify/WP-118.md` §4.4; an
index out of range for the run's `Declared` makes the run
`incomplete`. With an empty `Declared.files.rebuilt` the section is
still written when `hints` is not empty: the one exception to
WP-118's P0 (an empty list changes no byte), accepted before the first
release because no shard outlives the build that wrote it
(`digest.md` §11).

```
ExistingUse := existing: list<uv>    indices into Declared.existing that some entity matched; strictly ascending
               local:    list<uv>    indices into Declared.existing_local that some entity matched; strictly ascending
```

Section **34, `existing_use`** (WP-144), in an `ok` shard of phase
`verify`, written only when not empty (`existing` or `local` non-empty).
Records which entries of `Declared.existing` and `Declared.existing_local`
matched some entity during the walk (`slip_digest::Output::existing_use`).
`rule_use` (48) is not touched. An index out of range for the run's
`Declared` makes the shard not this run's (`failed`, `slip_verify::run`).
Every `ok` shard's section is bounds-checked against `Declared`, and only
`verified` and `mismatch` shards are folded (as `rule_use.kept` is);
entries no folded observer matched are listed in the report like a `kept`
key with 0 observers and change no verdict (§9.2, §9.4).

Sections of a shard of phase `verify` (`spec/model.md` §8): **23,
`surplus`** (WP-143), **24, `binding`**, **48, `rule_use`** (29 before WP-220 fix round 2), **33,
`rebuilt_use`**, **34, `existing_use`**, **35, `ownership`** and **36,
`token_use`**. (Id 22 is `digests`, §8.2; 26 is `spellings`, §10.4; 25 is
retired, below; 30 is not assigned.)

```
TokenUse   := tokens: list<TokenSeen>       strictly ascending by `token`
TokenSeen  := token:   uv                   index into `Declared.tokens`
              entries: list<EntrySeen>      in the table's order; at least one
EntrySeen  := rows:      uv                 rows of the entry that have an entity
              known:     bool               whether the entry's before-set was found
              vanished:  list<Gone>         sorted by (spec, name), no two equal; empty if not `known`
              witnessed: uv                 at most `rows`
              unrowed:   uv                 writes at the entry's name location no row explains
              missing:   opt<Missing>       present iff the entry is outcome-only (priority order below)
              context:   str                advisory context name, or empty
              homes:     list<Home>         strictly ascending by (key, ordinal)
              failed:    list<FailedRow>    in the rows' order; at most `rows`
Gone       := spec: KeyId, name: str
Missing    := spec: opt<KeyId>, spec_name: str, why: MissingWhy, unit: opt<KeyId>, unit_name: str
MissingWhy := no_unit = 1 | unit_not_matched = 2 | ambiguous = 3
            | row_vanished = 4 | no_row = 5 | unseated = 6
Home       := key: KeyId, digest: Digest, ordinal: uv
FailedRow  := spec: opt<KeyId>, spec_name: str, found: opt<KeyId>, name: str
```

Section **36, `token_use`** (WP-154 §5.5), in an `ok` shard of phase
`verify` when `Declared.tokens` is not empty. Format invariants (checked
after `ownership` in shard section order, `spec/model.md` §8): phase is
`verify`, status is `ok`; `tokens` strictly ascending by `token`; each
`entries` non-empty; for each entry: `vanished` empty when `known` is
false, `vanished` strictly ascending by `(spec, name)`, `witnessed <=
rows`, `missing` present iff the entry is outcome-only with the `why` and
optional fields dictated by the priority order (`!vanished.is_empty()` ⇒
`row_vanished` with `spec` present and `unit`/`unit_name` absent/empty;
else `unrowed != 0` ⇒ `no_row` with `spec`/`spec_name` absent/empty and
`unit` present; else `witnessed < rows` ⇒ `no_unit`/`ambiguous` with
`unit`/`unit_name` absent/empty or `unit_not_matched` with `unit`
present; else `!known` ⇒ `unseated` with `spec`/`spec_name`/`unit`/`unit_name`
absent/empty; else `missing` absent), `homes` strictly ascending by
`(key, ordinal)`, and `failed.len() <= rows`.

```
Surplus := rule: uv, references: uv
```

- `surplus` (section 23, `list<Surplus>`, WP-143 item 5) is present in
  an `ok` shard of phase `verify` under a non-empty rule table when at
  least one owned whole-namespace reference names a namespace with a
  dependency part and a rule-mapped owned view (`digest.md` §3.4), and
  absent otherwise. Invariants: non-empty; strictly ascending by `rule`;
  each `references` ≥ 1. Folded across `verified` and `mismatch` shards
  (checked for rule index in range on `unverifiable` shards, not folded);
  informational only, never changing any verdict.
- `binding` is present in every shard a verify job writes, whatever the
  parse's outcome and whatever the rules, and is taken from `Job.post`:
  M1's `slip verify` with nothing declared included, whose `declared` is
  the content id of the empty container it published
  (`spec/landed/verify/WP-114.md`). A shard the coordinator wrote for a
  worker that produced none (status `failed`) has no `binding`.
- `rule_use` is present when the outcome is `ok` and the rule table is
  not empty, and absent otherwise. Invariants: `uses` strictly ascending
  by `rule`; no `Use` with its three counts 0; `kept` strictly ascending.
  (`kept` and `kept_via` are WP-111's, and with them the payload took a
  new id: id 25, the payload before them, is retired. No writer writes
  it, and a shard with a section 25 is `UnknownSection`, as one with a
  reserved id is. What the format checks of a shard's age is its
  version (`SHRD` 1) and its section ids, critical ones refused when
  unknown: a shard written before WP-111 is refused by its section 25,
  not read with a payload it does not have. `spec/landed/verify/
  WP-111.md` §5.)
- `ownership` (section 35, WP-150 stage 2, `spec/model.md` §8.9) is
  present when the outcome is `ok` and the rule table is not empty (empty
  `[]` when the observer has no ownership list entries), and absent
  otherwise. Each digest names a content-addressed `OwnershipList` blob
  in the store. Stage 2 records and validates the section only; the
  cross-observer fold and verdict change are stage 3.

With the binding a verify shard says which declared changes, which
overlay and which pre shards it was made with; M1's shards did not
("Open questions").

### 9.2 Stale observers and unused rules

**Used created imports** (WP-512). The walk still records the raw counts
and their names. For each namespace rule whose direct count includes both a
using-declaration and its shadow, it can also report their distinct
mapped keys in `created` when both occur in `Declared.created`. This
evidence is independent of the 64-name diagnostic sample. The shadow's
key includes the mapped key of the imported entity. Kiln links the
shadow to its introducing declaration and target.

A reader sets `resolved` only when Kiln records a selected lookup route
through that shadow (including the selection for an instantiation) and
the target's namespace chain was mapped by the same rule. An injected
enumerator takes that chain from its enclosing enum. Presence among the
candidates, a lookup that bypasses the import and a target that stayed
in another namespace supply no such evidence. Nor does the first name of
a member access on a type-dependent object (`Name` in `this->Name::m()`):
it is looked up in the object's class when the template is instantiated
(`[basic.lookup.qual.general]`). Kiln's requalification answer
(`DependentMemberQualifier`) says which names these are; without a
preprocessing record to ask it with, no unqualified qualifier or type name
is evidence.

Four uses of an import are therefore reported stale: the fallback of such a lookup, when the object's class has no such
name; the first name of a member access without a written object in a class
with a dependent base (`Name::m()`, `Name::d`), which is looked up where it
is written but gets the same Kiln answer; a destructor name on a
type-dependent object (`x->~Name()`), for which Kiln records no route; and a
name behind a namespace there (`t.legacy::Name::m()`), for which Kiln records
none since WP-5523. In the last, `legacy` is searched in the class of the object
first, at instantiation, so the definition alone does not prove the use: an
object whose class has a member `legacy` never comes to the import. Kiln's
WP-5661 is to give the rows at instantiation. The using-declaration that the site
ladders add for such a name is one of these (`spec/landed/migrate/WP-567.md`).

A false report cannot accept a wrong image. In `slip verify` it makes the run
**not verified** (below). In `migrate run` a stale row alone refuses nothing. The run holds an image
back for a row that names a mover, and no other stale row makes a reader
unaccepted (`spec/landed/migrate/WP-477.md`). So a run can publish an image that
`slip verify` does not confirm. Its summary then counts the reader in
`publication.unverified`, without a name or a reason.

The run groups sightings by rule and both keys. For a sighting to count,
comparison must have consumed both created exemptions. The pair is used
if at least one such reader selected the import and verified, including
verification by outcome. Comparison still checks the binding against the
pre-image. A changed binding remains a reader finding. A shared header
can declare the import for every reader even if only one uses the name,
so a single verified lookup suffices, in any order. For each counted
sighting of a used pair, subtract just those two entities from the raw
direct count and its reported names. An unused import stays direct.
This rule changes neither a reader verdict nor the treatment of a kept
or changed exemption.

**Stale.** An observer is **stale** for a rule `r` if its remaining `direct(r)` or
its `kept_via(r)` is not 0, whatever the rule's kind (`kept_via(r)` counts
the kept entities `r` reached, through their own key or a level of their
namespace chain, below, for any kind of rule; WP-220 fix round 2). For a
namespace rule `direct` is the one below.
A stale observer is one finding of the run, `stale`, with the rule, the
observer and both counts.

**Stale for a namespace rule** (WP-111). The namespace
itself merges, but its members do not: if one observer sees an owned
entity in `acme` and another still sees it in `legacy` (a second
declaration in a header that was not edited), each verifies, since under
the rule both have the key `(legacy, …)`, and the program does not link.
For a rule `r` of kind `namespace` a walk counts instead:

- `direct(r)`: the owned entities, not namespaces, that are members of a
  namespace that no rule matched and whose own key is the key `r`
  produces, or of a namespace inside it, and whose key is not in
  `Declared.kept`. These still live where `r` says the owned members
  left. (With no two producers of a key and no identity rule, §2.1, a
  namespace whose key `r` produces and that no rule matched is the one
  namespace left with the old key: "its own, unmapped key is `T(r)`" and
  "a level no rule matched" are one condition.)
- `kept_via(r)`: the entities whose namespace chain was mapped by `r`
  and whose key is in `Declared.kept`. These moved, and were declared to
  stay. (So are, for any rule `r`, the kept entities whose own key `r`
  matched; the reader refuses a kept key a rule produces, §2 row 3a, so
  only a hand-made list has one.)

An observer is stale for `r` if either count is not 0. `kept` lists the
owned entities that are members of the old namespace **on purpose**: one
that stays (an overload that argument-dependent lookup must find through
a dependency's type), and one the edit adds there (a compatibility
declaration, which is also `created`). Dependency entities are not
counted and are not listed: no rule reaches them (§2.1), but for those
of the next paragraph.

**A dependency entity by the per-inclusion rule alone** (WP-111 review
F2). An owned header (`own2.h`, under an owned root, not edited) that an
observer includes only through a read-only file (`dep.h`) makes its
entities dependency entities in that observer (§2.1, the include-chain
rule), and so no rule reaches them there; another observer that includes
it directly, or defines the entity in owned code, may move it. Counted
as a dependency entity it would count for nothing, and a run in which
one observer moved `legacy::f` and the dependency's binary still refers
to it would verify. So for a namespace rule's counts, an entity that is
a dependency entity **only by the per-inclusion rule**, every
declaration of it in a file the run's files say is owned or rebuilt (its expansion
location in a file, a name token spelled in a file in one too), none in
a file read-only by its own path and none of the kinds that are in no
file, is counted as an owned member is: `direct(r)` unless its key is in
`kept`. It cannot be `via` (its key is not mapped). Not kept, the
observer that left it is stale; kept, an observer that moved it is stale
by `kept_via`: both are right, since the dependency's binary holds the
name and it cannot move. An entity the dependency itself declares in
`legacy` (one declaration in a file read-only by its own path, or whose
name a read-only file's macro spells) stays uncounted
(`crates/slip_digest/tests/rules/stale/inclusion-chain-left`,
`-left-kept`, `-moved`, `-moved-kept`, `-readonly-declaration`,
`-readonly-expansion`, `-spelled-in-dependency`). Its
namespace is keyed in its own view, the dependency view, as its key is;
the chain of levels is climbed as for an owned member. *The cost*,
beside "The cost of the include-chain rule" (§2.1): an observer whose
owned code is behind a generated read-only includer (a precompiled
header, a unity-build main file) counts every owned member it reaches
through it that was left in the old namespace, so a correct migration
that leaves members in `legacy` on purpose lists them in `kept` for that
observer as for any other, for an includer that is not declared rebuilt.

Why this is the condition: two observers disagree about an entity with
key `K` when one has it in the old namespace and the other reaches `K`
through `r`. If `K` is in `kept`, the second is counted in `kept_via`;
if it is not, the first is counted in `direct`. Either way one of them
is stale, and neither count needs anything from another observer. A
`kept` key that no observer has is reported like an exemption no
observer needed (§2.2).

`Use` gets the field `kept_via: uv`; a `Use` is present when any of its
three counts is not 0.

**Every kept key is proved** (WP-220 fix round 2). A key of
`Declared.kept` names a pre-image entity that stays: an entity whose key
is its own, unmapped key, of a kind that can stay. The walk classifies
each entity whose mapped key is a kept key `K`, first match wins:

| State | Condition | Effect |
|---|---|---|
| `unfit` | the entity is a namespace (name its members), or its key's parent is not a namespace or the root: a class member, an enumerator, a specialisation or friend keyed under its template or class, a local entity, `c_linkage`, `builtin` (`Walk::key_namespace`, structural) | the run is `not_verified` |
| `via` | its own key was matched by a rule (any kind), or a level of its namespace chain was | `kept_via(r)` for each such rule: the observer is stale |
| `held` | otherwise: its own key `K`, nothing mapped; a dependency entity qualifies | none |

and writes one `KeptUse` per kept key some entity has (`RuleUse.kept`).
The run folds, per key, the folded observers with an entity of each
state: a key with `unfit` in some folded observer makes the run
`not_verified`; so does a key `held` in no folded observer, when every
observer of the plan is selected and each one's `rule_use` is folded
(`verified` or `mismatch`). Under `--only`, or with an observer whose
rule use is not read (`unverifiable`, `failed`, `unchanged`), such a key
is listed (`held 0`) and changes no verdict: the run claims less, or is
not verified for another reason. Presence itself is the comparison's:
where the pre-image has `K` and the post-image lacks it, that is
`removed K`, which `kept` excludes (§2 row 3a). Why it is exact: where
the pre-image has `K` the post-image has a unit of mapped key `K`
(comparison), which is `held` or `via`, and `via` is stale; where the
pre-image lacks `K`, a post-image `K` is `added` unless `created`.

**What "inside" and "member" mean** (WP-111's decisions,
`spec/landed/verify/WP-111.md`):

- *Lexically, at every depth*: an entity is counted for each namespace of
  the chain of namespaces around it (its parent, keyed from its own view,
  §2.1 rule 2, and that namespace's parents), up to the global namespace.
  A level whose own key no rule matched and that `r` produces adds `r` to
  the entity's `direct` set; a level a rule `r` matched adds `r` to its
  `via` set. A kept entity counts `kept_via` for its `via` set; any other
  counts `direct` for its `direct` set. Each rule at most once per entity
  and count.
- *An inline namespace and the unnamed namespace* are namespaces of the
  chain like any other: a member of `legacy::v1` or of `legacy::(anonymous)`
  is inside `legacy`.
- *A nested namespace that a second rule maps elsewhere*: a member left in
  it is inside both: `direct` for the rule that produces the nested
  namespace's key and for the outer rule. Fail closed: the outer rule
  still counts it. The cost: an edit that leaves an owned entity in
  `legacy::detail` while `legacy` moves, which is not wrong if it is
  meant, must list it in `kept`.
- *A namespace reached through two rules*: one rule per level (a nested
  namespace mapped by its own rule inside one mapped by another); each
  rule gets the count, once. Two rules that produce one key are no table
  (§2.1).
- *Who is a member*: an entity keyed directly under a namespace, not a
  namespace, and owned (a dependency entity is keyed in the dependency
  view, and no rule reaches it), or a dependency entity by the
  per-inclusion rule alone (above). An **existing** entity (§2.1, WP-144)
  is owned and is counted as a member with its chain climbed in the
  dependency (unmapped) view, as `only_by_inclusion`'s is: it is never
  `via` (and never `kept_via` for a rule matching its namespace's mapped
  view), and it counts `direct` for any rule that produces a level of its
  unmapped chain unless its key is in `Declared.kept` (so under chained
  rules `legacy => acme` and `acme => modern`, an existing `acme::y` left
  behind counts `direct` for the second rule unless kept,
  `tests/rules/existing/existing-not-direct`, `chained-existing-left`,
  `chained-existing-left-kept`). A class member follows its class; a
  specialisation and a member of one are keyed under their template, and
  a friend under its class, so neither is counted; a deduction guide is
  not counted **only when its template is a dependency entity** (pitfall
  N29 `good-5`: an owned guide beside a dependency's template, which
  [temp.deduct.guide] keeps in the template's scope, which the run cannot
  move); a guide of an owned template is counted like any owned member,
  left behind `direct` (`tests/rules/stale/deduction-guide-of-dependency`,
  `guide-of-owned-template-moved`). That a guide left in another scope
  than its template's does not parse is not relied on. Since Kiln
  WP-3272 (`a610d83aa`, in the pin since WP-163) Kiln rejects one, as
  clang 19 does, so no valid source leaves an owned guide behind and
  WP-111's `guide-of-owned-template-left` (whose post-image held one) is
  gone (`spec/landed/digest-kinds/WP-163.md`). An entity with C
  language linkage has the parent `c_linkage` and is not counted. A
  namespace's own key is not counted in `direct` (the merge of §2.1);
  a namespace a rule matched counts in `via`, as before.
- *`Declared.kept`* is compared with the entity's mapped key, the key it
  has under the rules, as the walk gives it. The walk records, per index
  of `kept` some entity had, its entities by state (`RuleUse.kept`, one
  `KeptUse` each, above); the report lists every kept key in its
  `exemptions` with the folded observers that had it (list `kept`, §7.1,
  after `removed`) and in `agreement.kept` with its `held`, `via` and
  `unfit` observer counts (§9.4). A key no folded observer held makes the
  run not verified as said above.
- *`Declared.existing` and `Declared.existing_local`* (WP-144): the walk
  records which indices some entity matched in section 34
  (`ExistingUse`), folded over this run's `verified` and `mismatch`
  shards. Every entry is listed in the report's `exemptions` after `kept`
  with its count of matching folded observers (list `existing`, and list
  `existing_local` with its `"file"` / escaped path); an entry no folded
  observer matched has `observers` 0 (returned by `Report::unseen_existing`
  and `Report::unseen_existing_local`) and changes no verdict.

**Why this is the condition.** The claim of §1, for a rule, is that the
entity it names has the new name. Two observers disagree about an entity
when one reaches its key through the rule and the other has it without.
`direct(r) = 0` in every observer says no observer has it without: every
observer that has the entity reached it through the rule, or no observer
has it at all. In an observer that has the entity both ways the two
collide and both are indeterminate (§2.1), so that case was already a
finding; the count catches the observer that has only the old one.

**Interim fail-closed guards on skipped conditional groups** (WP-180
fix rounds 1 to 3, §2.1). At Kiln pin `040bc36bf`, Kiln's
preprocessing record records every skipped conditional group
(`PpRecord::conds()`, outcomes `NotTaken` and `NotEvaluated`) but not
non-conditional directives inside a skipped group (`kiln/spec/pp.md`).
Rather than scanning source bytes or leaving hidden-inclusion shapes
determinate, the walk applies two fail-closed checks (including
`IncContext::Imported` conditionals):

1. *Tainted files (`ownership/skipped-group-in-tainted-file`)*: when a
   non-read-only file `X` is tainted by a skipped, header-unit `import`,
   or `skipped_by_own_macro` read-only inclusion, if any instance of `X`
   (excluding only `skipped_by_own_macro` instances) — or an imported
   unit on a read-only chain — has any skipped conditional group,
   `<order>` is marked indeterminate with cause
   `ownership/skipped-group-in-tainted-file` and the opener's
   `file:line` (`tests/rules/owned/skipped-group-in-tainted-file`,
   `skipped-elif-not-evaluated`).
2. *Read-only files and read-only chains reading an owned macro
   (`ownership/skipped-group-reads-owned-macro`)*: in every instance
   whose site is on a read-only chain, and in every instance of a
   read-only file (the main file included), if a skipped conditional
   group has a condition — or an earlier branch of the same conditional
   — that read an owned or influenced macro, `<order>` is marked
   indeterminate with cause `ownership/skipped-group-reads-owned-macro`
   and the opener's `file:line`. Owned, influenced, `cleared_by_owned`
   and a faithful `pop_macro` are §2.1 rule (2) (a)–(e): one walk of the
   translation unit in preprocessing order with one conditional stack,
   in which a read-only `#define`, `#undef`, `push_macro`, `pop_macro` or
   entered inclusion made under a taken read-only group that read an
   owned or influenced macro is influenced (so a dependency macro
   derived from an owned one, at any depth, is owned), and an undefined
   name is a hit while an owned or influenced `#undef` / `pop_macro` of
   a read-only, command-line or predefined definition has not been
   undone by a read-only `#define`. This refuses external Lakos guards in read-only
   files (`tests/rules/owned/skipped-external-guard-ro`), unguarded
   dispatch headers on read-only chains
   (`tests/rules/owned/skipped-dispatch-no-decls`), and foreign-macro
   guards with a non-MI tail
   (`tests/rules/owned/skipped-foreign-guard-tail-decl`), while leaving
   platform guards (`#ifdef _WIN32`) and read-only-defined X-macro
   guards (`skipped-xmacro-default-def-init`,
   `skipped-xmacro-default-def-enum`) determinate.

Both causes are deferred (§2.1, `spec/digest.md` §3.4): applied to
`<order>` only in a translation unit where a rule matches a key, and
otherwise carried in the post shard's section 44 to the run, which is
then not verified (§9.3). Deciding them per translation unit alone is
*a per-translation-unit deferral whose premise is made false by the
very content it guards* (WP-180 fix round 4, MF-D1): the group skipped
can be what holds the only key a rule matches
(`ownership_observers.rs::wp180_fr4_x1_only_witness_matches_nothing`,
`wp180_fr4_x1c_dependency_signature_in_the_skipped_group`).

At Kiln pin `fba458ceb`, Kiln WP-3728 (`PpRecord::skipped_inclusions()`)
narrows rule (1) and the read-only-file half of rule (2) to skipped
groups containing a skipped inclusion directive (`has_skipped_inc`;
non-read-only files on a read-only chain remain checked on all skipped
groups, and `-fkiln-pp-record=full` / `PpRecordScope::Full` is required
per Kiln WP-3729, failing closed on `Structure` scope). *Named limits*:
(a) *residual WP-3728 limits*: a two-step skipped group holding a
`#define`, `#undef`, `push_macro`, `pop_macro` or `#line` (no `#include`;
`i10`) controlling a later skipped `#include` in a read-only file, and a C++20
`import "own.h";` inside a skipped group (not a `#` directive), are not
caught by `has_skipped_inc` (the former classic non-MI `#ifndef ... #else ... #endif`
`q14` over-refusal is now determinate); (b) *command-line macros
and predefines (indeterminate where the group holds a skipped
inclusion)*: command-line `-D`/`-U` and compiler predefines are not
owned, and where the observer's and dependency's build flags differ a
skipped conditional group in a read-only file or on a read-only chain
whose condition (or an earlier branch) reads one may be taken in the
dependency's build (`-DDEP_BUILD`, `-DOWN_H`, `-DDEP_NO_OWN`,
`-DDEP_NO_F`, `-U`; `wp180_fr3_command_line_macros_are_a_named_limit`,
`wp180_limit_iii_x1c_d_counts_and_notes_without_refusal`,
`wp180_limit_iii_wa_e1_rename_cmdline_define_counts_and_notes`). Every observer-side `-D`, definition-ending `-U` (`f11`), or derived
command-line macro hit (`SF-F1`, `f01`, `f01b`; a read of an evented
name or of `__COUNTER__` in a judged group, `WA-g1`, `g06a`, `g06c`,
`h01`–`h03b`, `h08`, is refused by §2.1 (d), (f); excluding
compiler predefines, flags other than `-D`/definition-ending `-U`, plain
`-U` of an undefined name, and groups refused by rule (2), never counted;
under §2.1 limit (iii)'s contract: the count is informational and per
observer; it is a lower bound, and the classes below are the known ways
it is off: the named over-counts U1, U4, U5 (short-circuited
operands `f10`, a same-either-way `__COUNTER__`/`__LINE__` read, the per-macro
breakdown crediting each macro of a site's union with the site's whole
count) and under-counts L1–L7 (directives in a skipped group `MF-g1`;
macro-named `#include` `WA-g2`, `g10`, refused by §2.1 (g) in read-only
text unless a closed world accepts it; `#line` `h09`, `h09b`, refused by §2.1 (f); macros the observer
never mentions; predefines and other flags; a `-D` macro whose
replacement in the dependency's build would run a stack event or
`__COUNTER__`, or name another macro in a pragma operand, `k1`–`k4`;
an unjudged group reading an evented name), a zero count never proves
independence from flags, and a group reading an evented name (`h04`,
`h05`–`h05f`, `r07`) is refused by §2.1 (d) when judged, not counted;
following §2.1 (iii)'s nesting rule `N-F3`) is counted
in `verify.ownership.cmdline_skipped_groups` and emitted as a
deterministic per-site note via section 47 (§9.4). A skipped inclusion of
an owned file or of a macro in any skipped group makes `<order>`
indeterminate (`spec/landed/verify/WP-242.md`). Any other such group
is not refused, to be narrowed later by a token-level
content check of skipped groups. A `-D` that reaches an inclusion's
condition through a definition made in a group it governs (WA-1) is a
derived hit (K3 and an owned `#undef`
or `#define` (rule (2)(c)) changing a `-D` remain refused, and so,
with design 180r3, is a judged read of a name an owned bracket
`push_macro`, `#undef`, `pop_macro` made evented, `N-F2`);
(c) *a read-only definition is taken as present in the dependency's
build wherever it is made*, including under an owned taken group or in
a read-only header owned code includes (`skipped-v13`), and an owned
`#undef` of a read-only guard that re-enters here a file the
dependency's build skips (`r2a`, `r2c`, `r2d`, clang 1 / 0, accepted;
§2.1 (V2) takes the instance as entered there too); (d) *header
units*: an owned header that a read-only header unit includes is not
tainted by the import (a header unit's locations do not chain back to
the import site); `UnitInfo/imports` keeps every translation unit that
imports a header unit indeterminate, which is what keeps it safe
(`wp180_fr3_header_unit_known_wrong_behind_imports_h2` pins the
present, known-wrong list behind that cause); a real header-unit
import without a built module file is an `Entered` row and produces no
`IncContext::Imported` conditional, so the checks' imported path is
tested only synthetically (`wp180_fr2_mf2_imported_context_skipped_conds`);
(e) *former interim over-refusals removed by Kiln WP-3728 at pin
`fba458ceb`*: an owned X-macro definition read by a read-only `.def`'s
default group (`skipped-t01-ro-def-owned-xmacro`, LLVM's
`Instruction.def` idiom) and an owned feature macro read by a read-only
header (`skipped-t02-owned-feature-macro`, the `WIN32_LEAN_AND_MEAN` /
`NOMINMAX` idiom) are now determinate because their skipped groups
contain no inclusion directive;
(f) *accepted over-refusals of a guarded first inclusion*: a read-only
header whose first inclusion is influenced (made under a read-only
group that read an owned guard) and which the dependency's own header
includes again unconditionally (`skipped-d04-guarded-infl-first`, and
its `#pragma once` form in one header, `skipped-d04c-once-infl-first`)
is refused, although the dependency's own build makes the same
definition: the observer's translation unit does not re-enter the
header, so what that second inclusion would define is not shown, and
the walk keeps the first inclusion influenced throughout;
(g) *events only the dependency's build runs* (§2.1 limit (vi);
design 180r3): under F1, rule (2) (d), (f), (g), (h) refuse every judged
read of an evented name or of `__COUNTER__`, `__LINE__`,
`__INCLUDE_LEVEL__`, every translation unit that reaches a computed
inclusion in read-only text (under a closed world, one whose operand is not
clean) and every guard skip of a disturbed guard,
named over-refusals until the rule moves onto Kiln's shadow preprocess
(P3). A push and its pop both hidden in owned macros (`j1`), an
owned-chosen stack operand naming a macro with no other stack event
(`J1B`), a hidden `_Pragma("once")` (`D`; `vh`, the other way round)
and a `_Pragma("once")` in a macro argument under an owned group (`vj`)
remain known wrong answers (`vh`, `vj`: ledger row 89, Kiln's once
location). A `#pragma once` in a skipped group (`vg`) is (ii)'s, and a
once or guard skip a command-line macro decided (`vc3`, `vc5`) is
counted under (iii) (`verify.ownership.cmdline_once_guard_skips`).

**A stated limit: TU-local entities of one name** (WP-111 review F3).
Two translation units may each have their own entity of one name and
key in `legacy` with internal linkage (`static int helper()`, or one in
an unnamed namespace inside `legacy`). If the edit moves one and leaves
the other, the program is correct (no symbol is shared), yet one observer
is stale whether or not the key is kept: not kept, the one that left it
counts `direct`; kept, the one that moved it counts `kept_via`. The run
fails closed: such an edit cannot be declared at this version (a rule
for the moved one alone, of any kind, produces the key the other still
has, which counts in that rule's `direct`; with no rule the moved one is
a difference). Pinned by `tests/rules/stale/tu-local-left`,
`tu-local-moved-kept` and `unnamed-member-left`; "Open questions".

**Unused rules.** A rule with every count 0 in every observer whose
`rule_use` is folded (§9.3: those `verified` or `mismatch`) names an
entity no such observer has. It is reported with the run, like an
exemption no observer needed (§2.2), and changes no verdict: a rule that matches
nothing changes no key (`digest.md` §3.4, "A rule that matches nothing
changes nothing"), so it cannot make a comparison equal; what it can do
is hide a typo, which the report's line shows (WP-140 item 3). A rule used
only in `unverifiable` observers is listed unused, and a `kept` key
seen only there is listed with 0 observers; when any observer is
`unverifiable` the text says over how many observers the fold ran (§9.4).

**A namespace used through its owned view** (WP-140). A dependency
namespace that owned code opens, or that has an owned member, has a unit
in the owned view (`digest.md` §3.4); when that unit is written (its key
differs from the namespace's own), the rule that matched its key counts
`via` once for the namespace, however many owned openings it has
(`tests/rules/views/two-owned-openings`). Before WP-140 that key was only
a level of its members' chains and the rule had `via 0`, which read as
unused in an observer whose every owned member of the namespace moved
(`tests/rules/stale/dependency-opens-target-moved`: `via 1` now). Its
members' `direct` and `kept_via` are as above: the owned view's key is
the level their chain climbs.

### 9.3 What is added to the run (§7)

**Created import evidence** (WP-512). Each reported key must be declared
created, occur at most once per rule and account for one keyed direct
name of that rule or one of its unsampled direct entities. An inconsistent
shard fails the observer. An absent list gives no evidence. Apply §9.2
before testing the run for stale pairs. When all selected readers
verify and no other finding remains, the aggregate verifies, by outcome
if required by a reader. A used pair cannot improve a reader verdict or
remove any other finding.

**This run's shard.** To the condition of §7 (its content id is the
`shard` of the observer's last `Job` entry in the run's record) M2 adds:
if a worker wrote it (its status is not `failed`), its `binding` is the
run's (the same `declared`, the same `overlay` or the same absence of
one, the same `pre`); and if it is `ok` and the run's rules are not
empty, it has a `rule_use` whose `rules` is the run's `rules_id` and an
`ownership` section (section 35, empty when the observer has no entries,
WP-150 stage 2). A shard
that fails any of these is not this run's: the observer is `failed` (§7), as
for any shard another run left. So is an `ok` shard with a `rule_use`
under no rule or naming a rule past the table or a `kept` index past
`Declared.kept`, or whose `named` disagrees with its counts (WP-220 fix
round 2: per how, the rows and `named_more` add up to the sum of the
`direct`, `kept_via` or `unfit` counts; per rule, or kept index for
`kept_unfit`, there are no more rows than its count; and a rule's
`unlisted_rowless` counter, §9.1, is no more than its rows leave out),
an `ok` shard with an `ownership` section (section 35,
which holds only `OwnershipList` blob content ids) when the run has no
rules, one whose `relaxed` section (section 58, `model.md` §8.11, WP-187)
contains an entry with both `changed` empty and `strings == 0`, has any
non-empty `changed` when the declaration has no namespace rule (changed set
sites are accepted only under one; `strings > 0` is accepted without one
since WP-285), has any non-empty
`changed` without a namespace rule having a non-zero count in the shard's
`rule_use`, or has any `strings > 0` when the image is not an overlay with
spans, and one whose `spellings`
is absent although the overlay has obligations, present although it has
none, or refused by the fold (§10.4), and an `ok` shard with an
`ownership_pending` section (section 44, `spec/model.md` §8; WP-180 fix
round 4) or a `cmdline_skipped` section (section 47, `spec/model.md`
§8; WP-180 limit (iii) option (c)) when the run has no rules. A shard a worker wrote without a
`binding` is never this run's, whatever the image and the rules (the
exception M1's runs had, a tree image and no rule, was removed with the
job's writing of `binding` in every shard: `spec/landed/verify/WP-114.md`).

**The map shard a verdict compared against.** A `verified` or `mismatch`
verdict names the map shard it compared against by content id (its
`pre`). It is believed only if that is the map shard the run reads for
the observer: §7's `failed` row "a `verified` or `mismatch` verdict whose
map shard is absent or not `ok` (the pre shard it compared against is
not the one the store has now)" is checked by content id, not by status
alone, so a map shard replaced within a round (`Store::publish` renames
over an existing shard) makes such a verdict `failed`, with the reason.
`Report::add` and `Report::add_at` take the map shard as `MapShard`
(§9.5). Bytes at the map shard's address that are not a valid map shard
of the observer (they do not decode, or are of another observer, phase or
round) are `MapShard::Unusable`: not `ok`, and the reason says that, not
"no map shard". An `unverifiable` verdict is not held to it: it is not believed
as a comparison (§7: the observer is `unverifiable` whatever its map
shard is), so no result of a comparison is read from it. That is not
because it compared nothing: one ended by a guard after the sums (R1, G2,
R2, §5.3) or after the full comparison (G3) compared against the map
shard the job read, and names it as `pre`; but its findings are not the
run's. Nor is its `rule_use` folded: it is checked as any other and not
folded ("Which `rule_use` is folded", below).

**Which observers.** The check is over every selected observer. With
rules, every selected observer whose map shard is `ok` has a job (§5.5),
so each has a `rule_use` or is in a state that already keeps the run
from being verified. One that Rule U makes `unchanged` (§5.5) had its
`rule_use` folded as a `verified` or `mismatch` observer's is: it is
stale, or holds a kept key, exactly as it would be without Rule U.

**The run's verdict**, in full, with the additions in italics:

- **verified**: at least one observer was selected; every selected
  observer is `verified` or `unchanged`, with none of the exceptions below;
  *no selected observer is stale;
  every obligation passed (§10.3); the ownership fold found no
  conflict and no unkeyable entry (§9.6); and, when the declaration has
  a namespace rule, no observer's shard has an `ownership_pending`
  section*;
- **not verified**: some observer is `mismatch` or `not_parsed`, or
  a changed string or whole-entity change bars strict verification (§7); *or
  some observer is stale; or some obligation failed or was seen by no
  observer (§10.3); or the ownership fold found a conflict or an
  unkeyable entry (§9.6); or the declaration has a namespace rule and
  some observer's shard (this run's, `ok`, whatever its verdict) has an
  `ownership_pending` section*;
- **incomplete**: neither of those.

A stale observer, a failed obligation, an ownership conflict or
unkeyable entry, and (under a namespace rule) an `ownership_pending`
section are facts about the post-image, like a `mismatch`: they make the
run not verified also when other observers are `unverifiable` or
`failed`. Without a namespace rule an `ownership_pending` section is the
limit `open_configuration` (below) and bars nothing.

**The ownership causes a translation unit dropped** (section 44, WP-180
fix round 4, MF-D1). Step 1's walk of the post-image under the run's
rules (§5.2) is the only walk that applies the table. Where it holds the
skipped-group causes of §2.1 rule (2) pending and no rule matches a key
of the translation unit, it drops them from `<order>` (`spec/digest.md`
§3.4: the digests are the empty table's) and the job writes them, with
the first opener (`file`, `line`, `column`; 0, 0 when not located), in
the shard's `ownership_pending` section. Its verdict is unchanged: a
`verified` verdict with the section stays `verified` for the observer,
and, under a namespace rule, the run is not verified by the section
(above; without one it is a limit, below). The section is
read from every `ok` shard of this run, whatever its verdict, after the
shard passes the checks of "This run's shard". Section 44 is critical
(`spec/model.md` §5): a reader that predates it refuses the shard
("unknown critical section"), so no older reader takes it as a shard
without the finding; a shard without the finding is byte for byte what
it was before the section existed. A consumer that turns the
observers' results into a verdict reads it through the report:
`slip verify` (§7) and `slip check` (`spec/edits.md` §10.5), which give
the run's verdict to `slip transform`'s conclusion.

**Section 44 and the declaration: the limit `open_configuration`**
(WP-290). Whether section 44 bars the run is decided by the trusted base
from the declaration alone (`slip_verify::run::ownership_pending_blocks`):
it bars the run when `Declared.rules` holds a rule of kind namespace,
alone or beside rules of other kinds. No consumer, flag or option
decides it, and none turns the limit back into a bar. Under a namespace
rule nothing changes: the section is the run reason `ownership_pending`
(§7.4), the observer's reason of that name, the migration's reason
`ownership` (§10.5), and the report's `ownership pending` lines and
`agreement.ownership_pending` (§9.4), byte for byte as before WP-290.
Without one, each observer whose shard has the section is a **limit**
`open_configuration` at the section's opener: it is no reason of the
observer or of the run, the run's verdict and tier are what the rest of
the run gives, and the limit is printed by every consumer (`slip verify`,
`rename`, `check` and `apply`, §9.4, `spec/edits.md` §10.5) and stored in
the result (`limits`, `spec/edits.md` §8.5), each naming the opener
(`file:line:column`) and the observer's main file so the user knows
where to look. Where a skipped inclusion would lead is Kiln's fact, and
the section is the walk's record of it; Slip does not refuse at plan time.

What the limit knowingly no longer stops: a read-only dependency header
holds

```
#ifdef DEP_WITH_OUR_API
#include "owned/api.h"
inline void g() { owned::f(); }
#endif
```

in a group no compile command of the run enters. Renaming `owned::f`
(a function rule, no namespace rule) breaks the dependency's own build
with `DEP_WITH_OUR_API` on, and neither this run nor the build sees it:
the group's tokens are never parsed in any observer. When the walk holds
a cause for the group (§2.1 rule (2): a condition that read an owned or
influenced macro, or a tainted file; or, as here, an inclusion of an owned
file, whatever skipped it, `spec/landed/verify/WP-242.md`) in a
translation unit no rule matched a key of, the run reports
`limit open_configuration at <dep.h>:2:1 in <main>`. Under a namespace rule the same shape
still bars the run (a namespace move changes every entity under it, and
the migration keeps its verdicts). A translation unit that matches a
rule key applies the causes to `<order>` (indeterminate), with or
without a namespace rule: the limit is only the dropped-cause case.

**Command-line-hidden read-only skipped groups** (section 47, WP-180
limit (iii) option (c)). Under a non-empty rule table, step 1's walk
records every read-only skipped conditional group whose condition (or an
earlier branch) read a command-line `-D` definition, a `-U` undefine
that ended a definition (`DefSource::CommandLine` with `ended.is_some()`),
or a macro derived under one (excluding compiler predefines and groups
already refused by rule (2)) in section 47 (`cmdline_skipped`) and
counts them in `verify.ownership.cmdline_skipped_groups` (both omitted
when 0). The run folds section 47 from every accepted `ok` shard of this
run (whatever its verdict, after `ours` accepts the shard), summing the
total count and deduplicating sites deterministically by `(file, line,
column)` with unioned sorted macro names, observer count, and least
plan-position `first` observer. Section 47 itself is
**informational**: it never changes any observer's state or the run's
verdict. A group that read only a compiler predefine is not in section 47
or that counter. What a skipped inclusion in any of them adds to `<order>`
is in `spec/landed/verify/WP-242.md`.

**Read-only includers cutting owned headers** (section 64, `read_only_cuts`,
ignorable). Under a non-empty rule table, step 1's walk records every
read-only file on an include chain that made an owned or rebuilt file
read-only — either by directly including a non-read-only boundary file
(`entered`, e.g. a vendored test framework header such as
`gtest/gtest-printers.h` including an owned customization hook
`gtest/internal/custom/gtest-printers.h`, or every read-only link on a
multi-link read-only include chain `outer.h -> inner.h -> hook.h` in one
run) or by WP-180 guard-skip tainting a non-read-only file (`tainted`,
e.g. `llvm/ADT/bit.h` included via an earlier owned chain and guard-skipped
inside the read-only chain). When a file is already entered directly through
a read-only cutter on its own include chain (including an include cycle
beneath that cutter), that cutter reports the boundary under `entered` rather
than falsely under `tainted`. Unlike WP-118's `rebuilt_use.hints` (section
33), section 64 is not restricted to files under the observer's command
`directory` or uncovered by `--readonly`: it fires for any read-only cutter
outside or inside the build directory. Each shard keeps the first 16
cutters in path order and only the count of the rest (`cuts_more`): a
cutter sorting after the 16th is not named by this shard, whose section
holds only that count. Per cutter it keeps the first 16 `entered` and
the first 16 `tainted` paths in path order, and the counts of the rest
(`entered_more`, `tainted_more`). Each count is exact for its own shard;
folded across shards it is not (§9.4, "Folded counts"). Because section 64 is ignorable (`>= FIRST_IGNORABLE`), older readers
skip it without refusing the shard. The run folds section 64 from every
accepted `ok` shard (rejecting it when the run has no rules) order-independently
(taking the union of `entered` / `tainted` paths and the per-cutter / per-run
maximum of `entered_more`, `tainted_more`, and `cuts_more`) into the report's
`agreement.read_only_cuts` JSON object (omitted when empty) and renders
`note: read-only includer ...` lines in text only for `mismatch` or stale
observers (so clean `verified` runs emit no noise); the text's lists fold
the same way, but only over the shards of `mismatch` or stale observers. For a cutter covered by
an explicit `--readonly` entry, the note states that it is read-only by the
user's `--readonly` choice and does not advise `--rebuilt` or `--owned`.
Section 64 is **informational**: it never changes any observer's state or the
run's verdict. *(LLVM `BitTest` note: on LLVM's `BitTest.cpp`, marking
`third-party/unittest` rebuilt or owned eliminates all 19 `Changed` and 45
`Removed` findings from the gtest read-only cuts, but `BitTest` still ends
`mismatch` with 64 `Indeterminate` findings in gtest headers from Kiln
WP-3026 `kiln/pattern-mem-initializers`, tracked by WP-214.)*

**Which `rule_use` is folded** (WP-114, as §10.6 does for `spellings`).
Stale pairs, used rules and the states of `kept` keys are read from the
`rule_use` of this run's `verified` and `mismatch` shards only. That of
an `unverifiable` shard is checked as above (present exactly when the
run has rules, the run's `rules_id`, no index past the table or past
`Declared.kept`; a shard that fails is not this run's) and not folded:
the fold says what the run's post-image did with the rules, and an
`unverifiable` observer's post-image may not be the run's (a guard of
§5.3 refused it, or it changed during the job). Such an observer is
`unverifiable` whatever its counts, so the run is `incomplete` (status 4)
on its account, never `not verified` by a stale pair of it. *The cost,
accepted*: an observer `unverifiable` only for a reason of its pre-image,
whose post-image is the run's, has real counts, and a stale pair there is
not reported until the observer verifies; the run is not verified
meanwhile. A shard that fails before its verdict (`failed`, `diagnosed`,
`rejected`) has no `rule_use` to fold.

**Cross-observer G-pat witness fold and residue `pattern_unwitnessed`** (WP-189).
Over every `verified` and `mismatch` shard of this run (never `unverifiable`,
matching `rule_use` and `spellings`), each `Accepted` entry of section 58 with
non-empty `changed` folds its changed sites, set sites and the string
sites a pattern defers (§4.4, WP-526), by `(a.pattern, cs.index)`
(per changed site, over the whole run, independent of observer order). A site
is **witnessed** iff at least one folded shard reports `cs.rows > 0` for that
`(pattern, index)`. Any changed site whose folded `rows == 0` across every
observer of the run is recorded in `Report::patterns().unwitnessed` as an
`UnwitnessedPattern { key, file, name, index }` (strictly ascending by `(key,
index, file, name)`). Unwitnessed pattern sites are **residue** of category
`dependent`, reason `pattern_unwitnessed`: `slip_verify::conclude` sets
`State::VerifiedWithResidue` (never `State::Verified`), carries
`unwitnessed_patterns` in `RSLT` version 4 (`edits.md` §8.5), and requires
`--allow-residue` to apply.

With an effective closed-world premise, an unwitnessed site is eligible
for `verified-by-outcome` if every contributing comparison records it as
owned. The report retains the site in the unwitnessed listing and identifies
the outcome-tier acceptance. An observer gets that tier only when all its
remaining findings and unwitnessed sites are eligible for it. Its strict
verdict and residue are retained. With `--strict-patterns`, the usual
open-world comparison, verdict and residue rules apply. An actual
difference in a selection row remains a finding.

### 9.4 What is added to the report (§7.1)

The report keeps its name, `slip.verify.v1`. Every report gives the
booleans `closed_world`, `closed_world_effective` and `strict_patterns`.
When comparison used the premise, `observers.strict_verified` counts
strictly verified observers after accounting for pattern residue,
whole-entity exemptions and missing coverage. The comparison-state counts of §7.1 are unchanged.
For a closed-world plan or a run that used a whole-entity change,
`outcome_verdict` is `verified`,
`verified_by_outcome` or `not_verified`: the run tier of §7.4 (`strict`,
`by_outcome`, `not_accepted`). The outcome tier still needs
the run-wide agreement, ownership and spelling checks to pass.
When any selected observer could not be compared, a run that used the
closed-world comparison reports a run-wide failure.

The D-1 migration verdicts in §10.5 describe individual observers. The
run-wide verdict, `closed_world_effective` and agreement, ownership and
spelling failure reporting continue to describe the whole selected run.
A per-observer acceptance does not clear a run-wide failure or change the
exit status.

The `patterns.residue_observers` list gives each affected observer ID and
its site count when comparison used the premise. The `verified_by_outcome`
row of an observer that clears this residue includes `pattern_sites`.
The existing `keys` count covers only substitution and operand evidence.

Other members, each present only when it applies:

```
"overlay": <id of the OVLY container>                      for an image of the overlay form; "image" is then []
"agreement": { "rules": <n>,                               when Declared.rules is not empty
               "stale": [ { "rule": <index>, "observer": <id>, "main": <path>, "direct": <n>, "kept_via": <n>,
                            "entities": [ { "how": "direct"|"kept_via", "key": <id>, "keyed": <bool>, "name": <str> }, … ],
                            "entities_more": <n> }, … ],  /* entities: WP-220 fix round 2, the observer's `named` rows of the rule; entities_more the rest of its two counts */
               "unused": [ <index>, … ],
               "kept": [ { "key": <id>, "name": <str or null>, "held": <n>, "via": <n>, "unfit": <n> }, … ],  /* one per key of Declared.kept, in its order; omitted when empty; WP-220 fix round 2; name: the least name of a folded `kept_via` row whose key is the kept key or `kept_unfit` row of its index, null without one */
               "surplus": [ { "rule": <index>, "references": <n>, "observers": <n> }, … ],  /* omitted when empty; WP-143 */
               "ownership_pending": [ { "observer": <id>, "main": <path>, "causes": [ <cause>, … ],
                                        "file": <path>, "line": <n>, "column": <n> }, … ],  /* omitted when empty; WP-180 fix round 4; only under a namespace rule (WP-290, §9.3) */
               "cmdline_skipped": { "groups": <n>, "sites": <n>,
                                    "by_macro": [ { "macro": <name>, "groups": <n> }, … ],  /* top 20 root macros by groups desc, macro name asc; N-g1 */
                                    "listed": [ { "file": <path>, "line": <n>, "column": <n>,
                                                  "macros": [ <name>, … ], "groups": <n>,
                                                  "observers": <n>, "first": <main file> }, … ] },  /* omitted when empty; `listed` holds every site (only text is capped at 100); WP-180 limit (iii) option (c), SF-F2 */
               "read_only_cuts": { "cuts": [ { "file": <path>,
                                               "entered": [ <path>, … ], "entered_more": <n>,
                                               "tainted": [ <path>, … ], "tainted_more": <n>,
                                               "observers": <n>, "affected_observers": <n>,
                                               "first": <main file> }, … ],
                                   "cuts_more": <n> },  /* omitted when empty; section 64 (ignorable) */
               "token_cover": [ { "token": <index>, "read": <n>, "vouched": <n>, "covered": <n>,
                                  "not_instantiated": [ <main file>, … ] }, … ] }  /* omitted when empty; one per declared token some observer compared mapped, ascending by token: the cover check over the verify shards' `token_homes` (section 39); `not_instantiated` lists, in plan order, the observers with an entry that has no row and is not covered (WP-294, `spec/digest.md` §8.2) */
"limits": [ { "limit": "open_configuration", "position": <n>, "observer": <id>, "main": <path>,
              "causes": [ <cause>, … ], "file": <path>, "line": <n>, "column": <n> }, … ]
                                                           WP-290 (§7.4, §9.3): section 44 without a namespace rule; plan order; after "agreement", omitted when empty
"rebuilt": { "entries":  [ { "path": <entry>, "observers": <n> }, … ],
             "declares": [ { "file": <path>, "rule": <index>, "observers": <n>, "mapped": <n>, "left": <n>, "left_kept": <n> }, … ],
             "hints":    [ { "file": <path>, "directory": <path>, "observers": <n>, "first": <main file> }, … ] }
                                                           when Declared.files has a rebuilt entry or a hint exists; after "agreement"
"spellings": …                                             §10.5
"patterns": { "accepted": <n keys>, "pairs": <n>, "sites": <n>,   only when pairs > 0 (WP-189)
              "notes": [ { "key": <id>, "file": <path>, "name": <str>, "observers": <n>, "sites": <n> }, … ],
              "unwitnessed": [ { "key": <id>, "file": <path>, "name": <str>, "index": <n> }, … ] }
```

`stale` is sorted by `(rule, the observer's position in the plan)` and
holds every stale pair; `unused` is ascending. `"overlay"` follows
`"image"`; `"agreement"` and then `"spellings"` follow `"exemptions"`
and precede `"run"`. An `unseen` entry of `spellings` has `observers`
0, `first` and `found` null and an empty `name`
(`spec/landed/verify/WP-070.md` §2.6).

Lines added to the text, after the `exemption` lines and before `wall`
(when `Declared.existing` or `Declared.existing_local` is not empty,
`exemption existing <key> observers <n>` and `exemption existing_local
<key> observers <n> <path>` follow the `exemption kept` lines, and their
JSON objects `{ "list": "existing", "key": <id>, "observers": <n> }` and
`{ "list": "existing_local", "key": <id>, "file": <path>, "observers": <n> }`
follow `kept` in `"exemptions"`):

```
image overlay <overlay id>                       in place of the `image` lines of §7.1, for the overlay form
agreement rules <n> stale <n> unused <n>         when there are rules; `stale <n>` counts pairs
stale rule <index> direct <n> kept_via <n> <main file>    at most 100, then `stale: <n> more (see the report)`
  left <key> <name>                              under a stale line, each `direct` entity listed (`-` for a key with a cause); at most 16, then `  left: <n> more` (WP-220 fix round 2)
  moved <key> <name>                             under a stale line, each `kept_via` entity listed; at most 16, then `  moved: <n> more`
  not listed: <n> (see the report)               under a stale line, the entities of its counts the shard did not list (`named_more`)
unused rule <index>
kept <key> held <n> via <n> unfit <n>[ <name>]   for each kept key not held by some folded observer with via 0 and unfit 0 (WP-220 fix round 2)
ownership pending <causes, ", "> at <file>:<line>:<column> (no rule matched a key of <main file>; a dependency's own build may enter the group)    at most 100, then `ownership pending: <n> more (see the report)`; only under a namespace rule (WP-290, §9.3)
limit open_configuration at <file>:<line>:<column> in <main file>: <causes, ", "> (a group this build skips holds an inclusion; a configuration no compile command enters may read the changed entities, and this run does not check it)    WP-290 (§9.3): section 44 without a namespace rule, in plan order; at most 100, then `limit open_configuration: <n> more (see the report)`
skipped <include | embed> <operand> at <file>:<line>:<column> ...    the lines and counts of `spec/landed/verify/WP-242.md` §3
note: verify.ownership.cmdline_once_guard_skips <skips> (guard or once skip of a read-only file decided by a command-line macro or forced include; another build's flags may enter the file; not refused, limit (iii))    WP-247 fix round 1; omitted when 0
note: verify.ownership.cmdline_skipped_groups <groups> across <sites> site(s) (command-line macro skipped read-only conditional group; not refused, limit (iii))    WP-180 limit (iii) option (c); omitted when 0
note: cmdline skipped by macro[ (top 20 of <n>)]: <name>=<groups>, …    top 20 root macros by groups descending, macro name ascending on ties (N-g1); `(top 20 of <n>)` shown only when more than 20 distinct root macros occur
note: cmdline skipped group at <file>:<line>:<column> (<macros, ", ">) in <observers> observer(s) (first <main file>)    at most 100, then `note: cmdline skipped group: <n> more (see the report)`
dependent tokens: compared mapped <n>, not instantiated <k>[ (no observer instantiates them and no verified observer vouches the same copy: residue not_instantiated)]    WP-294; omitted when no observer compared a declared token mapped; the parenthesis only when k > 0
token not instantiated: #<index> in <main file>       one per token not instantiated and observer in which it is not, at most 100, then `token not instantiated: <n> more (see the report)`
surplus rule <index> references <n> observers <n>            informational (WP-143 item 5); one per rule with surplus > 0 (`references` summed over `verified` and `mismatch` observers)
agreement read <n> of <m> observers: rule use of <k> unverifiable not read    when there are rules and k > 0
rebuilt <entry> relied on by <n> observer(s)
unused rebuilt <entry>
rebuilt file <file> still declares <n> entit(y|ies) under the name rule <index> says was left (not regenerated)    at most 100
hint: <file> is read-only, is under the build directory <directory>, and makes code of the run read-only in <n> observer(s) (first <main file>); if the build writes it again from source, pass --rebuilt <file> (only if no binary outside this run was compiled against it)     at most 20
note: read-only includer <file> made owned or rebuilt header(s) read-only in [at least ]<n> observer(s) (first <main file>[; entered: <paths>][; WP-180 tainted: <paths>]); this cut may explain the mismatch — pass --rebuilt <file> (or its directory) if compiled from source in every binary that holds its names, or add it (or its directory) to --owned if Slip may edit it and rename its entities (in either case, only if no binary outside this run was compiled against it or that directory)     at most 20, then `note: read-only includer: [at least |up to ]<n> more (see the report)` (mismatch or stale observers only; fires inside or outside `directory`; the counts are "Folded counts" below)
note: read-only includer <file> made owned or rebuilt header(s) read-only in [at least ]<n> observer(s) (first <main file>[; entered: <paths>][; WP-180 tainted: <paths>]); this cut may explain the mismatch (read-only by your --readonly choice)     when `<file>` is covered by an explicit `--readonly` entry (never advises `--rebuilt` or `--owned`)
pattern differences accepted <n keys> in <n> observers, sites <n>, unwitnessed <n>   only when pairs > 0 (WP-189)
note: pattern_accepted: <name> @ <file> (<n> observer(s), <n> site(s))               at most 100, then `note: pattern_accepted: <n> more (see the report)` (all in JSON)
  unwitnessed pattern: <name> #<index> @ <file>                                      at most 100, then `  unwitnessed pattern: <n> more (see the report)`
```

**Folded counts** (section 64). A shard keeps the first 16 of each list in
path order (§9.3) and counts the rest. A count folded across shards whose
inputs are capped cannot be exact: a file one shard dropped may be listed by
another, or several shards may have dropped different files. So each folded
count is exact only when no shard it folds dropped anything; otherwise it is
written as a bound, never as an exact-looking number. A note's counts and
lists cover one scope: the `mismatch` or stale observers that hold the
cutter, including one that dropped it at its 16-cutter cap. A `verified`
observer is outside it, whether its shard listed the cutter or dropped it,
so no cap decides whether its files are in the note:

- `in <n> observer(s)` counts the `mismatch` or stale observers whose shard
  listed the cutter. It reads `in at least <n> observer(s)` when some other
  `mismatch` or stale observer dropped cutters (`cuts_more > 0`) and the
  cutter sorts after the last one that observer kept, so it may be one it
  dropped; call such a cutter's observer count **open**. `first` is the
  least plan position among those that listed it.
- `<paths>` of `entered` (and, the same way, of `tainted`) shows the first 4
  of the union of the paths listed by the shards of the `mismatch` or stale
  observers that listed the cutter. Let `u` be the union's size and `m` the
  greatest `entered_more` of those shards. When `m` is 0 and the observer
  count is not open, `+<u − 4> more` follows (exact; nothing when `u <= 4`),
  and the list is left out when `u` is 0. Otherwise the true number is
  unknown: a `mismatch` or stale observer that dropped the cutter may have
  entered more files through it, and a shard that omitted `m` files entered
  `16 + m` distinct ones. Then `at least <n> more` follows,
  `n = max(u, 16 + m) − 4` when `m > 0` and `n = u − 4` when `m` is 0, or
  `maybe more` when `n` would be 0 or less; and a list whose `u` is 0 is not left out but
  reads `entered: maybe more`. So an open observer count gives both lists,
  neither of them exact.
- The last line counts the cutters not named: the `s` shown cutters past
  the 20 printed, plus the cutters the `mismatch` or stale observers with
  `cuts_more > 0` dropped and no such observer listed. Observer `i` dropped
  `m_i` cutters, all sorting after the last it kept, so at least
  `l = max_i(m_i − c_i)` of them are unnamed, where `c_i` counts the shown
  cutters sorting after it, and at most `h = Σ m_i`. The line is
  `<s + h> more` when `l = h` (exact), `at least <s + l> more` when they
  differ and `s + l > 0`, and `up to <s + h> more` otherwise; nothing when
  `s + h` is 0.
- In JSON, `entered` and `tainted` are the unions of the paths listed by
  every shard that listed the cutter, `verified` ones included, so they may
  hold paths the note's lists do not (and more than 16); `entered_more`,
  `tainted_more` and `cuts_more` are the greatest count any one shard
  omitted, over the same shards (`cuts_more` over every shard), `observers`
  counts the observers whose shard listed the cutter, and
  `affected_observers` only the `mismatch` or stale ones among them. `first`
  is the main file of the first `mismatch` or stale observer, in plan order,
  whose shard listed the cutter; when there is none, the first observer of
  any state whose shard listed it. Each is
  exact as so defined, over the shards that listed the cutter; when any
  `*_more` (or `cuts_more`) is above 0, the true number of files or cutters
  is unknown, and is at least the bound above. The JSON does not mark an
  open observer count: its lists are those of the shards that listed the
  cutter, and an observer that dropped the cutter adds nothing to them.

An entry is **relied on** by an observer whose `rebuilt_use.relied`
has it; the fold is over every `ok` verify shard that has the
section, whatever its verdict. An entry no observer relied on is reported like an unused
rule and changes no verdict. A **hint** is a file that is read-only,
that no entry of the run's files covers, that lies under the
observer's command's `directory`, and that was the first read-only
file above an inclusion of a file not read-only by its own path
(`spec/landed/verify/WP-118.md` R1.3); it is printed for observers
that are `mismatch` or stale, and names the file, never a directory.
The `rebuilt` lines follow the `agreement read` line (WP-118).

`agreement read` follows the `unused rule` lines: `n` observers'
`rule_use` was folded (those `verified` or `mismatch`), of the `m`
selected, `k` of them `unverifiable` (§9.3). The JSON document needs no
member for it: its `observers` counts by state give the same numbers.

Nothing is added to the lines on standard error: those list observers by
state, and a stale observer's state is whatever its verdict made it.

### 9.5 Interface

The walk's half, in `slip_digest` (trusted base):

```rust
// Options gains `rule_use: bool`; Output gains `rule_use: Vec<slip_model::Use>`  (empty when off or when there is no rule)
// WP-111: Output gains `kept: Vec<u64>` (RuleUse.kept); `Declared.kept` is given by
pub fn digest_kept(input: &Input<'_>, options: &Options<'_>, kept: &[Digest]) -> Output;   // `digest` is `digest_kept` with none
```

`RuleTable::map` must then say whether a rule was applied; how
(`map_traced`, a second return value) is the implementation's.

The transforms that must name entities by key (`spec/edits.md` §4.1,
§9; `spec/api.md` §7.5) and the check of §10 get keys from
`slip_digest::query::Keys` (`docs/wp/WP-087.md`): one interface, over the
functions the walk uses, so a key it gives is the key a unit of the map
shard has. `Keys::with_rules` gives the keys of a post-image in the
pre-image's key space. A transform that gets a key wrong produces a rule
that matches nothing: the rule is unused and the entity's unit is
`removed` and `added`. It cannot produce a wrong `verified`.

The run's half, in `slip_verify::run` (trusted base), added to §7.3:

```rust
pub struct Stale { pub rule: u64, pub observer: Digest, pub direct: u64, pub kept_via: u64 }

/// §9.3 (WP-114): the observer's map shard as the run reads it: the `map` of
/// §7.3's `state`, `Report::add` and `Report::add_at` (before WP-114, its status alone).
pub enum MapShard {
    Read { status: Status, id: Digest /* its content id */ },  // a valid map shard of the observer, round 0
    Unusable,   // bytes at its address that do not decode, or are of another observer, phase or round: not `ok`
}

/// §9.3: the verdict of the states, with the two conditions over all observers.
pub fn combine(states: RunVerdict, stale: usize, obligations_not_passed: usize) -> RunVerdict;

impl Report {
    /// Before the first `add`, for a run whose image is an overlay: `add` then expects
    /// that overlay in each binding, and folds the overlay's obligations (§10.3).
    pub fn overlay(&mut self, id: Digest, overlay: &slip_model::Overlay);
    /// Before the first `add`: the round of the pre shards (default 0).
    pub fn pre_round(&mut self, pre: u64);
    pub fn stale(&self) -> &[Stale];                       // sorted by (rule, plan position)
    pub fn unused(&self) -> Vec<u64>;
    /// §9.4 (WP-143): informational per-rule surplus reference counts `(rule, references, observers)`, ascending by rule.
    pub fn surplus(&self) -> Vec<(u64, u64, u64)>;
    /// §9.2: the keys of `Declared.kept` no read shard of the run has, in its order.
    pub fn unseen_kept(&self) -> Vec<Digest>;
    /// §9.2 (WP-144): the keys of `Declared.existing` no folded shard matched, in its order.
    pub fn unseen_existing(&self) -> Vec<Digest>;
    /// §9.2 (WP-144): the entries of `Declared.existing_local` no folded shard matched, in its order.
    pub fn unseen_existing_local(&self) -> Vec<slip_model::declared::ExistingLocal>;
    pub fn spellings(&self) -> &[spelling::Outcome];       // §10.6; one per obligation of the overlay
}
```

`Report::add` reads `binding`, `rule_use` and `spellings` from the shard
it is given and applies "this run's shard" as far as the shard itself
decides it (the caller still decides it from the run record, §7);
`Report::verdict` is `combine` of `run_verdict(states)`, `stale`,
obligations not passed, and ownership issues (§9.6). `state` and
`run_verdict` are as in §7.3.

### 9.6 Ownership agreed between observers (WP-150)

When `Declared.rules` is not empty, every `ok` verify shard of the run
carries section 35 (`ownership`, `model.md` §8.9), listing the content
ids of the observer's per-file `OwnershipList` blobs in strictly
ascending order (`[]` when the observer has no entries).

**The two joins.** Across the run's folded observers, the pure fold
(`slip_verify::ownership`) joins sorted entry streams by key digest
alone (`Fixed.name` is display-only and is never joined):

- **Split (`split`, T join):** `made.key == fixed_T.key`. One observer
  read the entity as owned and moved it under a rule (`made`), while
  another read it as a dependency's entity keeping the pre-image name
  (`fixed T`).
- **Merge (`merge`, M join):** `made.post == Some(fixed_M.key)`. One
  observer moved an owned entity onto a post-image key (`made.post`)
  that another observer already reads as a dependency's entity
  (`fixed M`), or through a read-only include chain (S9, S17
  through-first). Because M joins on `made.post` rather than `made.key`,
  renaming an entity as it moves beside a dependency's entity of the old
  target name stays `verified`.

An `M` entry alone or a `T` entry alone is not a conflict.

**Bounded-memory fold and fail-closed blob reading.** The coordinator
(`slip_cli::ownership_fold::OwnershipFolder`) collects distinct blob ids
only from accepted `ok` shards of this run (as judged by
`Report::preview_ownership` — never from non-`ok` shards or shards not
this run's). Each distinct blob is read via `Store::read_blob` and
decoded as `OwnershipList` version 2 (`model.md` §8.9) at most once:

- **Fail closed on bad blobs:** if any blob named by an accepted `ok`
  shard (including an `unverifiable` shard) is missing, fails its
  content-hash check, fails to decode, or carries an unsupported version
  (including version 1), **every** observer naming that blob is marked
  `failed` (`Report::add_failed_at`) and none of that observer's lists
  are folded.
- **Unverifiable observers:** as for `rule_use` (§9.3) and `spellings`
  (§10.6), an `unverifiable` observer's blobs are checked (failing
  closed if bad) but its entries are not folded.
- **Bounded memory (`docs/wp/WP-142.md`):** entries from distinct valid
  blobs are spilled to framed temporary partition files under `<store>/tmp/`
  (cleaned up on completion or drop) and folded one partition at a time via
  `slip_verify::ownership::fold_part`. Each partition file ends with an
  explicit zero-length marker, magic, and record count checked fail-closed
  against both the footer count and the writer's expected count (with zero
  trailing bytes allowed); an out-of-range `list_id` returns an error rather
  than panicking. `OwnershipFolder::new` starts with one spill file and
  sizes partition fan-out dynamically from the bytes written
  (`parts_for_bytes`, target 4 MiB per partition, up to 256-way per level on
  consecutive MSB slices of `key`), so small runs open one file while large
  runs bound per-partition memory. Exact high-water byte and file counts are
  exposed via `Peak::counters()` as `verify.ownership.peak.{bad_lists,
  distinct_lists, meta_bytes, open_files, part_bytes, parts_used,
  spill_bytes}` and attached to `Report` (`Report::set_ownership_counters`)
  by `slip verify`, `slip check`, and `slip rename`.
- **Selection (`--only`):** the fold runs only over the selected
  observers and reports how many observers were folded.
- **Determinism:** each conflict `(key, kind)` and each unkeyable entry
  `(key, kind)` is deduplicated across observers, recording exact
  observer counts on each side and choosing the representative entry by
  least plan position (then deterministic path/line/column/rule
  tie-breaker) — completely independent of worker count or arrival
  order.

**Unkeyable entries forbid `verified` (fail closed).** Both an owned
`made` entry whose post-image key could not be formed (`post: None`) and
a dependency `fixed` entry whose as-if-owned or namespace-chain key could
not be formed (`FixedAs::Unkeyable`) are emitted by `slip_digest`,
counted in `verify.ownership.unkeyable`, reported under
`ownership.unkeyable`, and counted alongside conflicts in `combine`. The
ruling's principle is what one observer seeing every declaration would
say; an entity nobody can key cannot be shown to agree, so failing
closed is required. (`Made` with `post: None` still participates in the
T join in addition to being reported as unkeyable.)

**Verdict and `apply --write` refusal.** Any conflict or unkeyable entry
makes `combine` return `NotVerified` (exit status 1) without changing
individual observers' states (except bad-blob observers, which are
`Failed`). Because `slip check` and `slip rename` run the same ownership
fold, `conclude::permits` returns `false` and `slip apply --write`
refuses to write.

**Report (`slip.verify.v1` JSON and text).** In JSON, `"ownership"`
follows `"agreement"` when a fold result is attached:

```
"ownership": {
  "observers": <n>,
  "conflicts": {
    "total": <n>,
    "listed": [ {
      "kind": "split" | "merge",
      "key": <64-hex digest>,
      "name": <display name>,
      "made":  { "file": <path>, "line": <n>, "column": <n>, "rule": <index>,
                 "observers": <n>, "first_position": <n>, "first": <main file> },
      "fixed": { "file": <path>, "through": <path>, "line": <n>, "column": <n>,
                 "observers": <n>, "first_position": <n>, "first": <main file> }
    }, … ]
  },
  "unkeyable": {
    "total": <n>,
    "listed": [ {
      "kind": "made" | "fixed",
      "key": <64-hex digest>,
      "name": <display name or "">,
      "file": <path>, "through": <path>, "rule": <index or null>,
      "line": <n>, "column": <n>,
      "observers": <n>, "first_position": <n>, "first": <main file>
    }, … ]
  },
  "counters": {
    "verify.ownership.cmdline_once_guard_skips": <n>,    /* omitted when 0; WP-247 fix round 1, limit (iii) */
    "verify.ownership.cmdline_skipped_groups": <n>,    /* omitted when 0; WP-180 limit (iii) option (c) */
    "verify.ownership.peak.bad_lists": <n>,
    "verify.ownership.peak.distinct_lists": <n>,
    "verify.ownership.peak.meta_bytes": <bytes>,
    "verify.ownership.peak.open_files": <n>,
    "verify.ownership.peak.part_bytes": <bytes>,
    "verify.ownership.peak.parts_used": <n>,
    "verify.ownership.peak.spill_bytes": <bytes>,
    "verify.ownership.skipped_include_macros": <n>,    /* omitted when 0, as the next three; WP-242, limit (iii) */
    "verify.ownership.skipped_include_refused_observers": <n>,
    "verify.ownership.skipped_include_unread_files": <n>,
    "verify.ownership.skipped_includes": <n>
  }
}
```

`"counters"` is informational (matching `reduce.peak.*` in `edits.md` §5.6)
and omitted when no fold I/O counters were attached (e.g. pure `fold_lists`
callers). For `unkeyable` entries of kind `"made"`, `MadeEntry` in
`OwnershipList` v2 (`model.md` §8.9) carries no `name` field to keep blobs
compact, so `"name"` is `""` and text omits `<name>` (identifying the
declaration by `<key16>`, `<file>:<line>:<col>`, and `rule <r>`).

Both `listed` arrays are sorted by `(key, kind)` and truncated to the
run's findings limit (`limit`), with exact `total`. In text, after the
lines of §9.4:

```
ownership observers <n> of <m> conflicts <c> unkeyable <u>
ownership <split|merge> <key16> <name> made <file>:<line>:<col> rule <r> observers <n> first <main> fixed <file>:<line>:<col>[ through <path>] observers <n> first <main>
  says <what to do>
ownership unkeyable <made|fixed> <key16>[ <name>] <file>:<line>:<col>[ rule <r>][ through <path>] observers <n> first <main>
  says <why fail closed>
```

At most 100 conflict entries and 100 unkeyable entries are printed in
text, followed by `ownership: <n> more conflict(s) (see the report)` or
`ownership: <n> more unkeyable (see the report)` when truncated. For a
`split`, the `says` line advises keeping the entity with `kept` or
moving the dependency's declaration as part of the edit; for a `merge`,
it advises renaming the entity as it moves or keeping it with `kept`.

## 10. Spelled entities

M2 and M3. An edit's replacement can hold a **spelled-entity piece**: the
transform said which entity a name is to denote and Slip, or the
transform, chose the text (`spec/edits.md` §4.2; `spec/api.md` §7.1,
§7.2). The native rename writes one at every resolved reference it
renames (`spec/edits.md` §9.3). A digest cannot check that choice where
the unit that holds the name is declared `changed` (§2.2), and that is
where a respelled callee sits. So the choice is checked directly, by the
trusted base, in the post-image: the name where the piece landed must
denote the entity the piece records.

The check takes nothing from a transform, the reducer or the applier but
the obligations, and an obligation can only add a failure: no obligation
makes anything pass that §4 would not.

### 10.1 Obligations

```
Obligation := file: uv        index into the overlay's `files`
              lo:   uv
              hi:   uv        lo < hi <= the file's post size
              key:  KeyId     the entity meant, in the key space of the pre-image (§2)
```

The bytes `[lo, hi)` of the post-image file are the text of one spelled
piece, or of one identifier piece with a key (`api.md` §7.2 rule 6;
WP-132), of one accepted edit — whether a replacement or an insertion
(`spec/edits.md` §4.2, §7.1; WP-174) — and `key` is the `KeyId` the piece
carries. The two are one obligation: nothing below tells them apart.
Apply derives the range when it composes the post-image
(`spec/edits.md` §7.1). The obligations of a run are the `spellings`
list of its overlay, sorted by `(file, lo, hi, key)` with no two equal;
an obligation is named by its index in that list. An image of the tree
form has no obligation.

**Head obligations** (WP-385; `spec/landed/verify/WP-385.md`). An edit at
a head site writes the namespace qualifier of names whose anchor is made by
`##` or delivered from a macro argument, so the name has no name range in
the replacement list. The overlay's `heads` carry, per such site, the end
`hi` of the anchor's carrier and the members `(ident, key)`: each anchor
spelling and the entity it is meant to denote. Each member is an obligation,
numbered after the `spellings`, head by head. A name answers when its
anchor's carrier (its name range, the parameter body token an argument hop
substituted it for, or its paste chain's body tokens, also when it is the
left operand of a paste of two whose right operand was empty; from Kiln's record)
ends at `hi`; a member holds only when every expansion of the definitions
whose replacement list holds `hi` answered, each answer has a member's
spelling, and every answer with the member's spelling has its key.

### 10.2 In one observer

A migration overlay that admits residue records the affected pre-image files
and known observers (§8.3 of `migrate.md`). A selected observer recorded
there, or whose pre- or post-image inputs include a residue file, is
**unverified: residue**. This includes observers whose text is unchanged or
whose parser or verification job has an independent failure. Use
`state: unverifiable` and `message: residue` in the JSON report. Keep the
independent evidence where it is available.

No acceptance rule, including verification by outcome, can accept an
observer with residue. Consequently a run with residue observers cannot be
fully verified. If there is no independent stronger failure the run is
incomplete. A corpus judge reports residue separately from the verified
tiers, the accepted-by-verify error count and its judged denominators.
Other observers remain subject to the ordinary checks. The corpus harness
preserves positive grades from an incomplete report only when every
non-accepting observer has a residue marker and an underlying grade of
`verified` or `unchanged` (`harness.md` §6.6).

In the parse of §5.2 step 1, after the walk, for every obligation whose
file is in the parse's `inputs`:

1. The **written references** of the unit are the entries of Kiln's
   written-reference table that have a referent: the names that were
   resolved while the unit was parsed, **in every role Kiln records**
   (at this pin expression name, member name, qualifier component, type
   name, template name, base specifier, member initialiser and concept
   name; a role Kiln adds takes part the day it records it). The check
   asks what a name denotes, and a name denotes something whatever the
   syntax around it: a concept name in one use of a macro argument
   vetoes the argument as surely as an expression name in another.
   (`spec/api.md` §6.5 rule 3 lists the roles a transform is given as
   references, which is another question.) Entries equal in role, name
   range and referent are one reference. The table's entries **without a
   referent** (a dependent name, a name whose resolution failed) are
   **unresolved names**; they have name ranges as references do.
2. A reference's (or unresolved name's) **name range** is the file range
   of its name: the bytes
   of one file that translation turned into exactly the name's tokens,
   at tier 0, 1 or 2 (`spec/api.md` §5.4; `slip_kiln::ranges`, which is
   Kiln's `PpRecord::written_range` with its place, `spec/edits.md`
   §2.2; WP-369). At tier 2 the bytes are in a `#define`'s replacement
   list: the name range of the reference in **every expansion** of that
   definition, so each expansion's reference answers an obligation there,
   and one with another key, or an unresolved name in one expansion,
   fails it (rule 5). For a call under a namespace rule, rule 6 decides
   instead. A definition never expanded in the observer gives
   no reference, and its obligation is not seen. A reference
   whose name has no such range takes no part. Neither does one whose
   range lies in a file Kiln re-encoded when it loaded it (invalid
   UTF-8, `spec/edits.md` §2.3 `file_recoded`: its offsets are not the
   post-image's bytes), or in a buffer with no subject path (no file):
   an obligation there is answered by nothing, so it is not seen, never
   held.
3. A reference or an unresolved name **answers** the obligation if its
   name range is in the obligation's file, ends at `hi` and starts at or
   after `lo`. (A
   spelling `::a::b::f` is answered by the reference `f`; `a` and `b`
   end before `hi`.)
4. For each answering reference take the **origin** of its referent: the
   referent itself, or, for a specialisation or a partial
   specialisation of a template or a member of an instantiated class,
   the template or the member of the template it was made from (a member
   of a partial specialisation keeps its own origin: it is not a member
   of the template; and a friend declaration that does not define the
   function is not followed to the pattern's, `digest.md` §3.4;
   `slip_kiln::written::origin`). Take the origin's `KeyId` under the run's rules
   (`Declared.rules`; mapped keys, `digest.md` §3.4) **and the run's
   ownership**: the read-only files the verify job decides from the
   declared container's `files` (§2, §2.1 "Rules rename owned entities
   only"), the same `ReadOnly` the walk of the same parse is given. That
   is its key in the pre-image's key space. A name that denotes a
   dependency entity is compared under the dependency's own key, never a
   mapped one; whether a key collides (rule 5) is marked under the same
   ownership. An origin that is a namespace has several view keys when two
   parts share it (`digest.md` §3.4): the qualifier of a resolved name has
   the obligation's `key` when it is any of them (the next name decides), a
   using-directive's target only when its whole reading has it, and a
   namespace alias's target when its key in the owned view is that key,
   whether the reading is whole or not. That key is the one §4 step 5 R1
   reads the alias back with.
5. The obligation, in this observer:
   - **holds** if at least one reference answers, no unresolved name
     answers, and every answering reference's origin has the
     obligation's `key`;
   - **fails** if some answering reference's origin has another key, or
     no key (it is not a unit, is keyed by content, or its key is
     indeterminate or collides), or an unresolved name answers (`found`
     is absent; what a dependent name denotes is decided per
     instantiation, and the table does not say per instantiation);
   - is **not seen** if nothing answers: the bytes are in a conditional
     group the observer skips, in a macro argument the macro does not
     use, in the replacement list of a definition the observer never
     expands, or in a name the table does not record.

   Rule 6 replaces this answer for a call in a replacement list.

   An answer covers the names the table records at the range, and no
   other: a use of the same bytes that Kiln does not record, or records
   with no name range, cannot make the obligation fail (§10.7, the named
   hole).
6. **Calls in a replacement list, under a namespace rule** (WP-549,
   WP-610). An edit in a `#define` has one text and its obligation one key,
   `K`, but each expansion can select another overload. So the observer
   compares, expansion by expansion, what its parse of the original
   selected with what its parse of the post-image selects. The result
   replaces the answer of rule 5. `K` decides only what (c) says.

   **When.** All of these hold:
   - the run has a namespace rule;
   - the obligation is the only one whose range is the post range of a
     replacement, with text on both sides (a **markable** edit; an
     insertion is none), and this observer requires of it no written role,
     or the role expression name (D-1, below);
   - the end of the edit's post range is in the replacement list of a
     definition of the post-image parse, or this cannot be excluded: the
     preprocessing record is not whole, or a definition that may be in that
     file has no bytes;
   - a **call answers** in one of the two parses. That is a reference with
     the role expression name to a function or function template, whose
     whole written name, qualifier included, is exactly the edit's range in
     that parse, at tier 2; or an expression name without a referent at tier
     2 that ends where the range ends and does not start before it.

   Otherwise rules 2 to 5 decide. The rule is not limited to macros that
   make a string, and not to sites where two readers differ.

   **(a) What a parse selects.** The expected expansions are all expansions
   (Kiln's `PpRecord::expansions_of`) of every definition whose replacement
   list holds the end of the range. A header read twice gives two such
   definitions. The parse has an answer only if
   - the preprocessing record is whole and every definition that may hold
     the range has bytes;
   - each expected expansion gives at least one call that answers. A call
     belongs to the expansion that Kiln's `Origin::Body` names for its first
     token;
   - all calls of one expansion select one function. There is more than one
     if an argument is delivered several times, and their number counts;
   - that function's origin (rule 4) has a key: in the original under no
     rule, with every file read-only, and in the post-image under the run's
     rules and ownership, as in rule 4. Both are keys of the original;
   - no other name of rule 1 is at the place: none that ends where the range
     ends, does not start before it and is not such a call. Examples are a
     dependent name, a name in another role, an entity of another kind, and
     a written name that is longer or shorter than the range;
   - at least one expansion is expected.

   **(b) Which expansion is the same.** An expansion is known by its place:
   from the inner one out to the one written in a file, the place of the
   macro name that invokes it and the place of the `#` of its definition.
   Each place is a file and the byte range of the token, with the places of
   the `#include`s through which the file was read. The places of the
   original are carried to the post-image over the spans of the overlay. A
   parse has no answer if a place is inside an edit, in a file that changed
   and has no spans, in a file without a subject path or that Kiln
   re-encoded, or in no file, and none if two expected expansions have the
   same places. The order of the expansions, their number and their text
   identify nothing.

   **(c) One overload family.** In the original, all selected functions must
   have an identifier as their name, and have that name and the owner in
   common. The owner is the global scope or an entity with a key; a function
   with C linkage has none. `K` must be the key of a member of this family:
   an expansion of this observer selects it, or this parse declares a
   function or function template of that name and owner with that key. A
   spelling alone proves nothing. The post-image needs no such check,
   because it has to select the same keys. This check refuses a right image
   if the observer does not declare the function with key `K`
   (`spec/landed/migrate/WP-610.md`, Limits).

   **(d) The answer.** The obligation
   - **holds** if both parses have the same expansions, at least one, and
     each selects the same key in the post-image as in the original, with
     the same number of calls;
   - **fails** in every other case: a parse in which a call answers has no
     answer by (a) to (c), an expansion exists on one side only, or it
     selects another key or has another number of calls. This is so also if
     the new selection is `K`, and if every other expansion agrees.

   `found` (§10.4) is the key that the failure names. If the original has no
   answer (another family, two functions in one expansion), it is the key
   selected there, otherwise the key that the expansion selects now. A failure
   that names no key keeps the one that rule 5 had found, if that is not `K`,
   with both reasons in `name`.

   **(e) The parse of the original.** It is the one of §5.2 step 4, of the
   base with its overlay if the run has one. If the sums are equal (step 3)
   there is no such parse, so if a call answers in the post-image the job
   makes one for this rule alone. Its inputs must be those of the map shard.
   If they are not, or it does not parse, the observer is unverifiable
   (`pre-image: macro expansion inputs no longer match the map`). If the
   sums are equal and no call answers in the post-image, rules 2 to 5 decide.
   They also stay the answer of an observer that is unverifiable before the
   parse of the original, or because that parse fails or is no longer the one
   of the map shard (§5.3 R1, G2, R2).

   **(f) What it gates.** The answer is the observer's row in the
   `spellings` section, judged over the run as in §10.3, and it is the
   string claim of the edit for both sides (§4.4).

A name in a macro argument that is substituted twice gives two
references with one name range; each must have the key. So does a name
in a replacement list, once per expansion of its definition (tier 2):
`#define SIZE() sizeof(legacy::S)` expanded in three functions gives three
references with the one range of `S` in the `#define`. For a call under a
namespace rule each reference must instead select what it selected before
(rule 6): if `f` has overloads, `#define CALL(x) legacy::f(x)` can select
another one in each of three functions, and no single key is right for all.

A failed obligation does not change the observer's `Verdict` (§6): the
comparison is of digests and stays what it is. It is recorded beside the
verdict (§10.4) and judged over the run.

**D-1 post-parse evidence.** A provisional spelling in a namespace migration
(`migrate.md` §11.4) has an expected binding for each required reader.
Use the planned observer ID, including the command and input identity used
by verification. Two commands for the same main file can give two distinct
answers. Associate each answer with the site's exact post-image range using
the overlay's edit correspondence and Kiln's written-reference ranges. Use
the role and pre-image key space of rules 1 and 4. For a dependent name with
a complete definition-time candidate record from Kiln (WP-5210), compare
the complete keyed set to the reader's expected set. The comparison includes
the declaration key, the found declaration key and the recorded lookup mode
for each candidate. A resolved answer is distinct from a closed set even
when the set has one member. Match the complete written name to the overlay
range, then query Kiln at the terminal expression-name token. A namespace-wide
prefix rule covers the all-moved case. A partial move requires Kiln's
moved-set identity rule (WP-5220) when the key contains entities that
stay. Without the required identity correspondence, the answer is
unobserved. For a call that keeps its text, no reader states a set that is
in the destination already (`spec/landed/migrate/WP-801.md`). Taking a subset or
instantiating a template supplies no such proof. In the overlay, a scoped D-1 spelling role of 255 identifies
this candidate-set check. Its key is the tagged digest
`definition-candidates-v1` of the length-prefixed, sorted, deduplicated
candidate tuples (lookup mode byte, declaration key bytes, found key bytes).
Ordinary spelling obligations keep their existing role and key encoding.

Determine the required readers from the selected plan, its map evidence and
the verified input and written-site records. Include readers of the name
in either image. A reader can be excluded when those records establish that
it did not read the site in either image. A missing answer or a parse failure
is insufficient to exclude a reader that an edit reaches.

A reader that **no edit of the image reaches** is not required at a site that
is not asked of it (WP-798): it reads the base program, where every name means
what it meant, so it is no reader of the edit. The proof is the check of §5.5:
no input of its base parse and no file of its command has other bytes in the
image, by path and by identity, every file of the overlay has an identity, and
its image parse compared and read only files that are the same in both images.
It is required as before when any of this fails, and at a site that names it:
there its own answer counts. The report names each reader left out
(`base_readers`, §10.5).

A planned observer that could read the
site and whose post parse fails remains required. A failure with verified
scope disjoint from a site does not affect the site's reader set. A missing
or inconsistent plan, observer identity, or coverage record that prevents
establishing the required set prevents certification. When that failure has
no trustworthy scope, it also prevents individual migration acceptance.

Judge each site as follows:

| Result | Evidence |
|---|---|
| `refuted` | A required reader's determinate binding or complete candidate set differs from its expected answer, or a post-parse error has a Kiln physical caret within the candidate's exact post-image range in that observer. |
| `confirmed` | At least one required reader gives a determinate answer, and every required reader gives a matching answer for every recorded occurrence of the name at the site. A reader that no edit reaches is not required where the site does not name it (above). |
| `blinded` | Diagnosed readers account for every missing answer, and there is no attributable refutation. |
| `unobserved` | There is no determinate refutation. At least one missing answer has a cause other than a diagnosed reader, the reader set cannot be established, or there is no answering reader. |

Refutation takes precedence over missing answers. An unkeyed or incomplete
record, a failed reader without a diagnostic attributed to the site, and
absence of a complete dependent candidate record cannot confirm or refute
a candidate. Exact attribution requires the candidate overlay's verified
identity and written-site correspondence. A diagnostic's main file or
nearby source line alone is insufficient. Retain the original diagnostic
on its observer when no provisional site can be identified.

Kiln WP-5218 supplies the physical diagnostic location and macro chain.
Use the primary error or fatal caret from the completed overlay parse. Its
file and byte offset must belong to the reader's exact overlay input
contents and every reported primary error must be from the unit's own
diagnostics engine. For a macro caret, require Kiln's written spelling point
to equal that physical caret. Resolve the caret against one exact half-open candidate
range in the post-image, using the edit or kept-range correspondence. A
presumed location, an expansion frame alone, and a point shared by multiple
candidate ranges cannot establish attribution. A failed reader is
`judge_unattributed` if even one primary error remains unassociated.

A refuted, unobserved or blinded provisional site prevents acceptance of
every observer that could read it. A shared site that one observer confirms
while a second required observer fails to parse is blinded unless the
second observer's error refutes it. If the failed
observer was the site's only reader, no other observer may certify it. The
ordinary digest, agreement, ownership and spelling checks still apply
alongside the D-1 obligations.

### 10.3 Over the run

For each obligation of the overlay, over this run's `ok` shards whose
state is `verified` or `mismatch` (§7, §9.3):

| The obligation | Is |
|---|---|
| fails in some observer | **failed**, `denotes_other`: with the number of such observers, the first in plan order, and what that observer found |
| holds in at least one observer and fails in none | **passed**; the observers where it is not seen are counted |
| holds in no observer and fails in none | **failed**, `unseen`: no observer could check it |

A run with a failed obligation is not verified (§9.3). An obligation is
`unseen` also when the observers that would have seen it did not parse
or did not finish; the run is then not verified on that account as well
as theirs.

`unseen` is the conservative reading, and it is the rule
(`spec/api.md` §7.2 rule 5): text that no observer resolves was written
on a transform's word alone.

A head obligation's member (§10.1) that some observer left incomplete,
and that none failed, is `unseen` whatever the others held
(`spec/landed/verify/WP-385.md` §5).

An answer of a reader that no edit reaches (§10.2, WP-798) counts as not seen
at an obligation that the image asks of other readers only: every
`spelling_roles` row of the obligation is `candidate_only`, there is at least
one, and none names this reader. So `slip verify` over a published image gives
the answer that the migration gave. An obligation that an ordinary edit needs
too, or that has no such row, is judged over every reader. A run without a
migration has no such row.

The rules above govern ordinary spelling obligations. A D-1 obligation
uses the same verify parse but is judged using the D-1 rules of §10.2,
including the complete reader set and the KJ-1 answer when available.
An ordinary spelling row on its own cannot certify a provisional edit.
A run with a final D-1 site still refuted, unobserved or blinded fails verification.
If the site falls through to residue, record it and judge the run under
the residue rules of §10.2.

### 10.4 The `spellings` section

Section **26** of a shard of phase `verify` (`spec/model.md` §8); present
when the outcome is `ok` and the job's image is an overlay with at least
one obligation, and absent otherwise.

```
Spellings := seen:   uv              obligations whose file is in this shard's `inputs`
             held:   list<Span>      the obligations that hold, as runs of indices; ascending, no two touching
             failed: list<Failed>    strictly ascending by `index`
Span   := first: uv, count: uv       count at least 1
Failed := index: uv
          found: opt<KeyId>          the key, under the rules, of the origin of the first answering reference
                                     in unit order that does not have the obligation's key; absent if it has none,
                                     or if the first that fails is an unresolved name (§10.2 rule 1);
                                     for an expansion, as §10.2 rule 6 says
          name:  str                 that entity as a person would write it (§6.1), or, for an unresolved name,
                                     `<unresolved name: dependent>` or `<unresolved name: resolution failed>`,
                                     or the place of the expansion and what is wrong with it (rule 6);
                                     for the report only
```

Invariants: no index is in `held` twice or in both lists; the number of
indices in the two lists is at most `seen`. The obligations not seen are
the `seen` minus those. The decoder cannot check an index against the
overlay; the fold (§10.6) refuses an index that is not one of the
overlay's obligations or whose file the shard's `inputs` do not list, and
a `seen` that is not the number of obligations whose file the `inputs`
list, as a shard that is not this run's.

An overlay's head obligations (§10.1) are numbered after its `spellings`,
member by member; `seen` counts the members of the head obligations of the
files read too, and the members the observer left incomplete are section
50, `incomplete` (`spec/landed/verify/WP-385.md` §5).

Counters of the shard, beside those of §7.2: `verify.spelling.obligations`
(`seen`), `verify.spelling.holds`, `verify.spelling.fails`,
`verify.spelling.not_seen`; all four present when the section is.

### 10.5 What is added to the report (§7.1)

```
"spellings": { "obligations": <n>, "passed": <n>,          when the overlay has obligations
               "failed": [ { "file": <path>, "lo": <n>, "hi": <n>, "key": <id>,
                             "why": "denotes_other" | "unseen",
                             "observers": <n>, "first": <main file, or null for unseen>,
                             "found": <id or null>, "name": <str> }, … ],
               "base_readers": [ { "observer": <id>, "main": <path>,      when there is one
                                   "obligations": <n> }, … ] }
```

`failed` is in the obligations' order. `lo` and `hi` are offsets in the
post-image file. A head obligation's member (§10.1) has `hi` and `ident` in
place of `lo` and `hi`, and its text line `<file>:<hi> head <ident>` in place
of `<file>:<lo>-<hi>` (`spec/landed/verify/WP-385.md` §5). In the text, after the lines of §9.4:

```
spelling obligations <n> passed <n> failed <n>
spelling <why> <file>:<lo>-<hi> <key, first 16 digits> observers <n> <name>     at most 100, then `spelling: <n> more (see the report)`
spelling base reader <main> obligations <n>     at most 100, then `spelling base reader: <n> more (see the report)`
```

`base_readers` (WP-798) names each observer with an answer that was left out
because no edit reaches it (§10.3), in plan order, with the number of those
answers. The summary of `slip migrate run` names them at each place, in the
place's `base_readers`.

**D-1 migration verdicts.** For a D-1 migration verification report, add one
`migration_verdicts` row per selected observer in plan order, keyed by its
`observer` ID, for the exact image named by the report.

```
"migration_verdicts": [ { "observer": <id>,
                          "verdict": "verified" | "verified_by_outcome" | "unchanged" | "unverified",
                          "reasons": [ <str>, … ],
                          "sites": [ { "path": <path>, "lo": <n>, "hi": <n> }, … ] }, … ]
```

An `unverified` row gives its reasons and any known failing physical
sites in pre-image coordinates, sorted and unique. The lists are empty
for the accepted tiers. Report residue as `unverified` with reason
`residue` even when other failures also apply.
The existing comparison states, findings and harness observer lists keep
their existing meaning.

The tier of each row is §7.4's (WP-284): a row is `verified_by_outcome`
exactly when its observer's §7.4 tier is `by_outcome`, and a row whose
§7.4 reasons hold `pattern_residue` has the reason `pattern_residue`; the
reasons below are the migration's own, added to that one result.

A changed observer can earn `verified` only with a strict local pass and
`verified_by_outcome` only by passing the existing outcome rules, with all
applicable obligations confirmed and all relevant agreement, ownership and
coverage checks satisfied. Report `unchanged` only under §5.5 and subject
to the same applicable checks. Every failed check whose scope could include
the observer prevents its acceptance. A stale declaration rule or rejection
without a proven scope prevents any affected acceptance, and applies to the
entire selection when its scope is unknown. Plan and coverage integrity
remain required even for observers with successful post parses.

A failed ordinary spelling obligation affects observers that read its file.
A verified disjoint post-image input list excludes the observer from that
obligation's scope. An incomplete or inconsistent input list cannot prove
disjointness. The whole-run verdict still rejects an unseen or failed
ordinary obligation.

A parse failure in an identified observer may coexist with acceptance of
an independent observer. Once the closed-world premise is ineffective, an
individual verdict may use evidence valid under the existing open-world
comparison and acceptance rules. If the available evidence relied on
closed-world exemptions, compare the same parsed image under the open-world
rules. An observer without that evidence remains unverified. The whole-run
verdict and its failures remain as in §§7 and 9.4. For example, if A fails
to parse and B
is a clean reader of an independent, confirmed site, the run remains not
verified and B can earn its own verdict. If A is also a required reader of
B's provisional site, neither observer can earn a verified verdict for that
image.

The corpus judge grades individual D-1 observers using these rows. It
retains the whole-run verdict and the external compiler's verdict. A raw
comparison pass or a run-wide failure alone supplies no individual grade.

### 10.6 Interface

In one observer, in `slip_digest` (trusted base; `docs/wp/WP-096.md`):

```rust
// crates/slip_digest/src/spelling.rs
pub struct Obligation { pub file: Vec<u8> /* subject path */, pub lo: u32, pub hi: u32, pub key: Digest }
pub enum Spelling { Holds, NotSeen, Fails { found: Option<Digest>, found_name: String } }

/// One observer of the post-image. `obligations` are those whose file the unit read;
/// the result is parallel to it. `input` is the digest's view of `unit`.
pub fn check_spellings(unit: &slip_kiln::Unit<'_>, input: &Input<'_>,
                       rules: &slip_model::keys::RuleTable,
                       read_only: ReadOnly<'_>,           // the walk's `Options::read_only`
                       obligations: &[Obligation]) -> Vec<Spelling>;
```

It gets keys from `Keys::with_rules` (§9.5) under the same rules and
read-only files as the walk of the same parse, so the key it compares is
the key that walk gave the entity. It takes the unit
because the written references and the origin are
`slip_kiln::written`'s, which read a `Unit`
(`spec/landed/verify/WP-096.md`). The verify job
(`spec/exec.md` §8.6) calls it and writes the section.

Over the run, in `slip_verify` (trusted base), naming no Kiln type:

```rust
// crates/slip_verify/src/spelling.rs
pub enum Outcome { Passed { not_seen: u64 },
                   DenotesOther { observers: u64, first: usize /* plan position */, found: Option<Digest>, name: String },
                   Unseen }
pub struct Fold { /* one slot per obligation */ }
impl Fold {
    pub fn new(overlay: &slip_model::Overlay) -> Fold;
    /// One `ok` shard of this run; `Err` if the section names an obligation the overlay
    /// does not have or a file the shard did not read, breaks an invariant of §10.4, or
    /// has a `seen` its `inputs` do not give (§10.4).
    pub fn add(&mut self, position: usize, inputs: &[FileRef], section: &slip_model::Spellings) -> Result<(), String>;
    pub fn finish(self) -> Vec<Outcome>;
}
```

`position` is the observer's position in the plan (the `position` of
`Report::add_at`, §9.5), never the order of the calls, so the outcome
does not depend on it. `Report::add_at` folds the section of a
`verified` or `mismatch` shard only. That of an `unverifiable` one is
checked as `add` checks it, and a section it refuses makes the observer
`failed` as for any other, but it is not folded: its observer's
post-image is not the run's (a guard of §5.3 failed, or the parse found
something it could not compare), so neither what it held nor what it
failed is of the image the obligations are about. The observer already
keeps the run from being verified; folding its `held` could only let an
obligation pass on its word.

### 10.7 What it shows

For a name written as a spelled piece: in every observer that resolves
the name where the piece landed, it denotes the entity whose key the
piece carries, and at least one observer resolves it. For a call in a
replacement list under a namespace rule it shows that each expansion selects
the function it selected in the original (§10.2 rule 6). It does not show
that the edit was right to name that entity, and it shows nothing about
a literal piece, a copy, or a name the front end does not record a
reference for (a declaration's own name). Those are judged by the
comparison of digests alone.

**The named hole.** `Holds` covers the uses of the piece's bytes that the
written-reference table records with a name range (§10.2 rule 5). A use
of the same bytes elsewhere — the same macro argument substituted twice,
or the same header entered twice — that the table does not record, or
records without a range, cannot veto. At this pin that is a use made by
token pasting (`x##_`), which has no name range. Kiln's written-reference
table stage 3 (Kiln WP-1932, in the pin since WP-066) records the
shapes that were in the hole with it: a designator (`.x = 1`), a
using-declaration's name (`using a::x;`), a type-constraint's concept
(`template <a::C T>`), a friend's elaborated name (`friend struct
a::x;`), an explicit instantiation's or specialisation's target
(`template int a::t<int>(int);`). (A plain elaborated name, `struct x
s;`, is recorded as a type name and takes part.) Each shape has a test in
`crates/slip_digest/tests/spelling.rs` (`s10_7_hole_*`); the pasted use's
is pending, until Kiln records a range for it
(`spec/landed/verify/WP-096.md`, "For Kiln").

## Tests

- `crates/slip_verify/tests/compare.rs` — §3, §4, §4.1, §4.2 and §6, over
  unit lists written by hand: every rule of every step, each exemption
  preventing exactly its finding and no other, multiplicities, two units
  of one key, derived keys on one side, a key declared in one image and
  derived in the other, `file`, `pre` and `post` of each kind, the order
  of findings by rank (a `derived_changed` finding is within the first
  `limit` when ten thousand indeterminate findings exist, and alone
  with `limit` 1), the three ways of making a verdict, malformed groups,
  `comparable`, and `at_sums` over unsorted and duplicate groups.
- `crates/slip_verify/tests/groups.rs` — §4.1: for generated pairs of
  images (random units, groups, moves between groups, duplicates), the
  outcome through groups equals the outcome over all units; 12000 pairs
  from the fixed seed `0x5eed0016c0def00d` (`SLIP_VERIFY_SEED` overrides),
  the property asserted on every pair.
- `crates/slip_verify/tests/run.rs` — §7, §7.1, §7.3 over shards written
  by hand: every row of the state table, each of them against each map
  status; the run's verdict for every combination of two states and for
  no observer; `indeterminate_only` from the counters, including a
  verdict that lists fewer findings than it has; groups across observers
  and their order; `not_verified`; exemptions used by some,
  by none, and one key in two lists; golden JSON and text in
  `crates/slip_verify/tests/golden/run/`.
- `crates/slip_model/tests/declared.rs` — §2: the `DECL` container round
  trip; rejected forms (unsorted, duplicate, two rules with one match).
- `crates/slip_digest/tests/rules.rs` — §2.1: mapped keys under rules, one
  directory per case: a relocated namespace, a merged namespace, a renamed
  member, a swap, a collision, a rule that captures a pre-existing entity,
  and `rules/existing/` (52 cases, with `existing.txt`) plus
  `wp144_shared_detail_view_name_and_existing_use`,
  `wp144_dep_opened_listed_namespace_stays_and_existing_use`, and
  `tests/ns_holds_order.rs` `wp144_mutual_using_declarations_order_independent`
  (WP-144).
- `crates/slip_digest/tests/records.rs` — §2.3 "Records": the records of
  snippets, a fallback key, two entities of one name, and the id of every
  record's `Key` being its `KeyId`.
- `crates/slip_cli/tests/declare.rs` — §2.3 over records written by hand
  and over snippets: every line form, every error with its line number,
  the rule of a relocation into the global namespace, into an existing
  namespace and into a namespace another line relocates, `=`, and each
  rule checked by digesting the post-image with it and comparing.
- `crates/slip_digest/tests/trace.rs` — §6.1: tracing changes no digest
  (every pair test's sources, with and without) and every unit's second
  writing hashes to its digest; marks ascending and inside the stream;
  the site of a changed callee, a changed literal, a changed type of a
  declaration, a changed default argument; `refs` are the digest fields
  that are keys of units.
- `crates/slip_cli/tests/image.rs` — §5.1: refused images; the post
  command for roots at the start, in the middle and at the end of a word,
  twice in one word, as a prefix of a longer name (`/s` in `/sx`: not
  rewritten), `argv[0]` and `env` kept, `directory`, the added
  `-fmacro-prefix-map=` words and `__FILE__` under them in a parse;
  subject paths; the identity.
- `crates/slip_cli/tests/verify_job.rs` — §5.2–§5.4, the task run in
  process on trees the test writes: verified at the sums with one parse
  (`verify.reparsed` 0), a changed callee (mismatch, one pre request),
  an added declaration named and located on the sole post unit,
  a post-image that does not parse, and every row of the table of
  §5.3, each with its reason, G1 by an absolute `-I` into the subject and
  by a symbolic link, G2 by editing a header between the map phase and
  the job; the post shard without unit lists; the counters; `limit` and
  `locate`; a `CompareError` as a failed job; the five reproducers of the
  WP-052 review (a failed probe and a shadowing header through a relative
  `-I` from outside the roots, a response file, another letter case and a
  symbolic link to the subject, drift outside the roots), each against the
  truth (the subject with the edit applied, mapped); L1 by a failed probe,
  a successful lookup and a lookup from outside both roots; the rules
  applied to the post-image and not to the pre-image.
- WP-483 checks the final loading iteration in `crates/slip_cli/tests/tasks.rs`
  with a declaration present only in a late-loaded overlay header. The
  `verify_job` unit tests exercise G3 under changed lookup targets with
  identical bytes, a newly successful lookup and a same-size edit.
- `crates/slip_kiln/tests/lookups.rs` — what Kiln's lookup log holds, each
  form through a real parse: `#include` both forms, `#include_next`,
  `__has_include`, `__has_include_next`, `#embed`, `__has_embed`,
  `-include`; `-imacros` and `-iwithprefix` refused by Slip (WP-163); an absolute name recorded, found
  or not; a
  lookup after five thousand; a lookup from another directory; the
  toolchain's directories in the list.
- `crates/slip_cli/tests/locate.rs` — §6.1 through the task: names from
  each image, the site of each planted difference at its line, the
  `what` of a reference and of an indeterminate unit, G3.
- `crates/slip_cli/tests/verify.rs` — §5, §7 and `spec/exec.md` §8.7–§8.9
  through the executable: the identity (verified, one parse per
  observer), an edit that changes a callee (mismatch, localised), a
  relocation with its declared file (verified), an edit that breaks the
  parse, a pre-image that did not parse (`never_parsed`), no map run, an
  empty selection, a stale shard of another run, the report and each exit
  status.
- `spec/pitfalls.md` and its tests — each catalogued hazard as a correct
  edit that verifies under its rules and a wrong edit that does not.
- `crates/slip_digest/tests/rule_use.rs` — §9: `via` and `direct` for a
  renamed function, an overload set with one rule per overload, a member
  of a specialisation, a declaration left under its old name beside the
  renamed one (a collision and a `direct`), one left alone in the unit
  (`direct` only), a merged namespace (not stale); the digests of every
  pair test are the same with `rule_use` on and off.
- `crates/slip_digest/tests/api_keys.rs` — §9.5: `Keys`
  (`docs/wp/WP-087.md` lists the cases).
- `crates/slip_verify/tests/agreement.rs` — §9.3, §9.4 over shards
  written by hand: stale and unused rules; a shard without a binding,
  bound to another overlay, to another `Declared`, to another `pre`; an
  `ok` shard without `rule_use` and with another `rules_id` (each
  `failed`); `combine` for every pair of a states' verdict and the two
  counts; the added members and lines against goldens, and an M1 run's
  report unchanged byte for byte.
- `crates/slip_digest/tests/spelling.rs` — §10.2, on post-image snippets
  with marked obligations: holds (a bare name behind a written
  qualifier, a fully qualified name, a function template whose referent
  is a specialisation, one overload among several); fails (another
  overload, a nearer declaration of the same name, a variable, an origin
  without a key, a name in a unit declared `changed`); under a rename
  rule (the post-image's new name has the pre-image's key); not seen (a
  skipped group, an unused macro argument); twice substituted with one
  use that fails.
- `crates/slip_verify/tests/spelling.rs` — §10.3, §10.4: every row of
  the table; an index the overlay does not have and a file the shard did
  not read; the invariants of the section.
- `crates/slip_cli/tests/verify_overlay.rs` — §5.1 "The overlay form"
  through the task: the post command and subject paths; O1 by a loading
  loop that a test hook stops before its end, so that an overlaid file
  is read from disk; O2 by a subject file changed after the map phase;
  an edit that adds an `#include` of another overlaid file (two parses,
  one shard); a missing blob and a blob that does not hash to its name
  (each a failed job);
  the `binding`, `rule_use` and `spellings` sections; an unchanged
  observer with and without rules (§5.5).
- Rule U (§5.5): `crates/slip_verify/tests/agreement.rs` `rule_u_*`
  (a `verified` and a `mismatch` job of an identical image `unchanged`; a
  stale identical image keeps the run not verified; a rule that matched
  a key keeps the comparison; a job that did not compare keeps its
  state; the identity check failing closed, by path, hard link, symbolic
  link, an input or an overlay file with no identity, the probed include
  the overlay would satisfy, a pre shard that is not the observer's `ok`
  map shard of the pre round; the walks-differ counter), and
  `crates/slip_cli/tests/wp283_rule_u.rs` (the right twin, the stale
  wrong twin through `slip check --edits`, the twin whose identical image
  already has the new name through `slip rename` and `slip check --edits`,
  a hard and a symbolic link to an overlay file, and the right twin of a
  script transform).

## Open questions

- **Keeping a word that leaves the subject** (if a corpus needs it). G5
  refuses a word spelled through the subject whose path leaves it to a
  place under no root (§5.1). Keeping such a word byte for byte in the
  post command, with no pair, is sound only when every subject directory
  the word walks through exists, unchanged as a directory (not a link),
  at the same place in the post tree: the post parse then walks the post
  tree's copy and reaches the same place, and spells it as the pre parse
  did. Checking that condition, per word, against both trees is a design
  of its own; it is the way to lift the refusal.
- **The tree form as an overlay** (long term; not to be built now). When
  Kiln's overlay is in the pin (`docs/wp/WP-066.md`), an image of the tree
  form can be parsed as an overlay of the post tree's files onto the
  subject's paths, with the observer's command unchanged: every file is
  then reached and spelled by its subject path, as in the real
  post-image. That removes the rewrite of §5.1, the map pairs and guards
  G1, L1 and G5 together, leaving the overlay form's O1 and O2.

- **Regenerated files in the overlay form** (WP-118, F1;
  `docs/wp/WP-165.md`). An overlay
  holds no post-image for a rebuilt file, so an observer in which one still declares what a rule says was
  left is `unverifiable` through an overlay, and the native rename
  refuses a name in one: a transform-driven namespace migration over
  generated files that open the namespace waits for it. Entries for rebuilt paths given
  by the user (a list of their own that apply never writes) would let
  a transform's run verify such a migration.
- **A generated `extern "C"` name** cannot be renamed by a rule
  (§2.1); WP-116's assertion may be the way to say it is the run's.

- **A literal operator as a rule's new name.** `relocate` moves a literal
  operator with `=` and cannot rename its suffix (`NotRenamable`: `<name>`
  is an identifier). A rename of `_km` to `_m` is a refactoring a tool
  makes; it needs a `<name>` form for `operator""_m` and nothing else of
  §2.1. Not urgent: such a rename is reported today, never silent
  (`spec/landed/pitfalls/WP-109.md`).

- **Name-derived values that changed** (`digest.md` §9, §4.4). WP-112
  answers the first part: a unit's names digest is compared and each
  change is a note, listed by the report and a finding under
  `--strict-names`. What remains open: (1) a note does not tell a change
  the declared rules account for (`legacy::f` printed as `acme::f`) from
  another (a parameter type requalified, an alias respelled), so a
  relocation notes every function of the moved namespace that holds an
  `assert`. A second names digest, computed with the strings' names
  mapped back by the rules, equal exactly when the rules account for the
  whole change, would separate them; its cost is a parse of Kiln's
  printed signatures or a second print with the rules applied
  (`spec/landed/verify/WP-112.md`, item 6). (2) `typeid(T).name()` is not
  a constant in Kiln and is neither verified by value nor noted. (3) A
  note is per key: the strings of a template's instantiations are noted
  per instantiation, and a pattern no translation unit instantiates has
  no string to note.
- **Agreement costs a job per observer** (§9, §5): with rules, every
  observer gets a job, also one Rule U makes unchanged. `spec/edits.md` ("Open questions") proposes a
  filter of key ids in the map shard so that an observer that cannot have
  a renamed entity is shown not to, without a parse.
- **Agreement for namespaces** (§9.2, "Stale for a namespace rule").
  A relocation that moves only part of a namespace's owned members under
  a namespace rule lists every member that stays in `kept`, which for a
  phased migration is most of the namespace. Whether a phase is better
  declared with one rule per moved entity, or `kept` given as a set of
  files, is to be decided with the namespace migration (M4).
- **TU-local entities of one name in two units** (§9.2, "A stated
  limit"). One left in the old namespace and one moved is correct, and
  one observer is stale either way. A `kept` key that holds for one
  translation unit only (`ExistingLocal` of §2, WP-144, is the per-file
  form `kept` could take, or an entity of internal linkage told apart by
  its unit) would let it be declared with a namespace rule; until then it
  fails closed.
- **Limits of `existing` and enumeration at scale** (§2.1 "Entities that
  were already there", WP-144). The eight stated limits fail closed: an
  existing entity renamed or relocated in the same run, or a rule on a
  member of an existing entity (whose parent is written in mapped terms
  without the existing lists: `rules/existing/member-of-existing-renamed`);
  an existing
  entity whose own key holds a redirected namespace-level reference
  (`rules/existing/probe-redirected`); two local or repeatable entities
  of one key, one existing and one moved, in one file
  (`rules/existing/local-one-file-both`); a typedef or alias of one name
  under both roots in headers no observer includes together; a C-linkage
  declaration in an existing opening of a namespace not listed whole; a
  reference from existing code that now names more (WP-143); enumerating
  every owned pre-image member of a shared namespace across 10^5 observers
  (needs map-phase candidate emission + reducer union or a full parse, a
  package of its own before the first real run); and a local existing
  entity whose file is renamed in the same run (its `existing_local` entry
  carries the pre-image subject path, so the post-image path misses).
- **References to a namespace that two views key** (WP-140; §2.1,
  "A dependency that itself opens `acme`"; `digest.md` §3.4). A
  namespace with a unit in each view keeps **one** key wherever it is
  written as a reference: its own, which for a namespace a dependency
  opens is the dependency's, unmapped. Nothing in the post-image says
  which pre-image namespace an owned reference meant, and a reference to
  a dependency's namespace by the dependency's name is what rule 1
  already promises. So after relocating `legacy` into `acme`, an owned
  reference that named `legacy` and now names `acme` writes `acme`,
  the pre-image wrote `legacy`, and the holding unit differs. The move is
  correct and fails closed; the motivating migration meets this
  wherever owned code aliases, `using namespace`s, or qualifies a
  dependent name with the moved namespace. Where it is written (every
  path that reaches `write_ref` or `write_canonical_nns` with a
  namespace), with fixtures in `crates/slip_digest/tests/rules/views/`:

  - an alias's target (`namespace L = legacy;`): held by the alias, own
    key, one per unit; `changed L` (`alias-redirected`).
  - a using-directive's target: held by the directive, keyed by content
    (the target is the key), one per unit; `removed <using_directive
    legacy>`, `added <using_directive acme>` (`directive-redirected`).
  - a using-declaration's qualifier (`using legacy::g;`): held by the
    using-declaration, keyed by content, one per unit; removed and added
    (`using-declaration-redirected`).
  - a qualifier written in a body, of a name not resolved at the
    definition (a dependent call `legacy::h(t)` with more than one `h`,
    a dependent-scope reference, a member-overload qualifier): held by
    the function, own key, any number per unit; `changed f`
    (`qualifier-dependent-overloaded`). Resolved at the definition (one
    callee, `qualifier-dependent-redirected`; a non-dependent call,
    `qualifier-non-dependent-in-template`), the callee is written, not
    the qualifier, and it verifies; so does a qualifier whose next level
    is a type (`dependent-type-redirected`, `member-qualifier-spelled`).
  - a qualifier in a signature's profile (`decltype(legacy::h(t))`):
    held by the function, whose key the profile is part of, any number
    per key; removed and added (`profile-qualifier-overloaded`; with one
    `h`, `profile-qualifier-redirected` verifies).
  - a qualifier in a type (`typename legacy::X<T>::type`, a dependent
    template name): held by whatever unit writes the type, own key or
    content as that unit is; differs where the namespace level is
    written, as above.
  - a reflection (`^^legacy`): unsupported, indeterminate either way.
  - a spelling (`spelled-nns`, the own spelling of a qualifier): writes
    a named namespace's identifier, not its key, and nothing for a
    namespace level of the own spelling; not affected.

  WP-141 build A (`digest.md` §3.4, "A reference to a namespace")
  writes the using-declaration's scope, the qualifier of an unresolved
  name in a stream and in a profile, and the qualifier of a concept-id
  by the part that holds what was found, so where the route is known
  `using-declaration-redirected`, `qualifier-dependent-overloaded` and
  `profile-qualifier-overloaded` verify; and a using-directive or an
  alias that names less than the pre-image's is now a finding
  (`views/c2-central-only-acme`, `c3-central-directive-untouched`,
  `a4-alias-both-parts-to-acme`, `a5-central-alias-untouched`).
  WP-143 adds alternates (§4 step 1a, §4.1 `tu_alt` and alternate group
  sums) and F3 empty owned openings, so `directive-redirected`,
  `alias-redirected`, the central split directive (`c1`, `c4`, `c5`,
  `c7`, `v1`, `v2`, `f3-both-guards-no-owned-acme`) and pitfall row N57
  verify without declaration. What
  still fails closed: an alias that named both parts (`a4`, `a5`; needs
  `changed L` today; a narrower `narrowed <alias>` form is proposed for
  the supervisor in `spec/landed/digest/WP-143.md` §3); a route through
  a using-declaration, whose shadow
  Kiln does not keep in a found set (the fixtures marked
  `# needs: kiln (found shadows)`); a name reached through an owned and a
  read-only directive both (`views/a1-owned-and-read-only-directive`); a
  dependent destructor name (`views/a2-dependent-destructor`); a
  qualifier in a type; a namespace named by its bytes in a signature
  (`views/q12-member-qualifier-in-signature`); and an unresolved
  `FriendFormKind::Specialization` row in a class template whose `found` set
  includes a staying old-root dependency candidate that never wins
  (`digest.md` §2.4, WP-238 re-check b SF2;
  `wp238_fr1_two_view_dep_loser_tmpl_overrefuse`).

  What a user can declare today: `changed L` for the alias, and a
  declared removal with `created` for a unit keyed by content
  (`removed <using_directive legacy>`, `created <using_directive acme>`):
  both verify, `crates/slip_cli/tests/verify.rs`
  `wp140_redirected_references_declared`. A function whose body differs
  is declared `changed` the same way; one whose profile differs needs a
  removal and a `created` of its two signatures. Each declaration is per
  unit, so the cost grows with the references, not the namespaces. A
  key that names which pre-image namespace an owned reference meant
  (the post-image cannot say, above) or a rule form that states it for
  a set of files is open: `docs/wp/WP-141.md`.
- **Ownership differs between observers** (§2.1, §9.6): **closed by
  WP-150** (stages 2 and 3; `spec/landed/verify/WP-150.md`). Each `ok`
  verify shard under a non-empty rule table carries section 35
  (`ownership`), naming content-addressed `OwnershipList` blobs
  (`model.md` §8.9). The run folds them in bounded memory (§9.6),
  joining `made.key == fixed_T.key` (splits) and `made.post ==
  Some(fixed_M.key)` (merges), failing closed on bad blobs and unkeyable
  entries, making the run `not_verified` and causing `slip apply
  --write` to refuse. `wp146_ownership_differs_between_observers_is_not_verified`
  in `crates/slip_cli/tests/verify_job.rs`, all `*_stage3` tests in
  `crates/slip_cli/tests/ownership_observers.rs`,
  `crates/slip_cli/tests/ownership_fold.rs`, and pitfall rows `N58` and
  `N59` pin it.
- **A dependency's header no observer includes** (§2.1, the first of
  the two holes; §8; WP-146 ruling 6). Where owned code defines an
  entity that a dependency's header also declares, and no observer of
  the run includes that header (`tests/rules/owned/observer-includes-owned-only`;
  `crates/slip_cli/tests/ownership_observers.rs`
  `s15_no_observer_includes_the_header_today`), no observer shows the
  dependency's reading: the entity is owned everywhere, moves, and the
  run is `verified` although the dependency's binary keeps the old name.
  Neither WP-116's check (owned code defines the entity) nor WP-146's
  fold (it needs one observer that reads the entity as a dependency's)
  closes it. The one remedy known: such headers parsed as observers of
  their own, named by the user (a header list, each parsed alone under
  the run's command). No package yet.
- **An empty namespace moved into one a dependency opens** (WP-140
  review F3). A pre-image `namespace legacy {}` that holds nothing, moved
  to `namespace acme {}` that a dependency opens, holds nothing in the
  post-image either, so `acme` has no owned view and the pre-image's
  `legacy` has no partner: `removed legacy`
  (`crates/slip_digest/tests/rules/views/empty-owned-opening`). The user
  declares the removal: `removed legacy` beside the `relocate`, which
  `slip declare` takes today and which verifies
  (`crates/slip_cli/tests/verify.rs`
  `wp140_empty_opening_moved_is_a_declared_removal`). The same holds of an
  owned opening that holds only a forward declaration of a dependency
  entity (`owned/owned-forward-then-dependency`).
- **Indeterminate units need pre-image detail.** Every group with an
  indeterminate unit is in `G` (§4.1), so an observer that has one needs
  unit lists even when nothing changed. Proposed: a map shard stores the
  unit lists of its groups that have an indeterminate unit, which are
  few. To be decided with the verify job (§5) from the corpus's
  `digest.indeterminate` counts.
- **Created units by key** only works where the reducer can compute the
  key: a namespace, a class, a variable, an alias, a using-declaration. A
  created function's key holds its signature's digest and a content-keyed
  unit's holds its own. Proposed: the walk marks units all of whose
  declarations lie inside text the overlay inserted, and `created` becomes
  "marked", with the inserted ranges as the declaration. Needs locations
  in the walk's interface, which is why it is not in M1.
- **`changed` checks little about the unit.** A spelled piece inside an
  exempt unit is checked (§10); nothing else in it is. The design asks
  for more of the edit's own obligations to be checked (the callee at
  this site is now `K`, for a callee the transform did not spell). The
  native rename exempts a pattern that holds a renamed dependent name
  (`spec/edits.md` §9.4), and a dependent name has no reference to
  check; the spelling rule proposed there would remove that use.
- **An obligation no observer resolves** fails the run (§10.3). Whether
  it should be a counted residue instead needs the preprocessing record
  to say why the bytes were not parsed (KR4). `spec/api.md` §7.2 rule
  5 states the rule as it is.
- **One key per spelled piece.** A name that different observers resolve
  to different overloads of a renamed function has one obligation with
  one key, and fails where the other overload is chosen; reduce already
  rejects such a site as `divergent`, which is decided
  (`spec/edits.md` §5.3). An obligation with a set of keys would accept
  it, and is not proposed while that decision stands. A call in a
  replacement list under a namespace rule is decided by §10.2 rule 6
  instead: verify accepts it if each expansion selects what it selected
  before, and a run with ladders can publish the site
  (`spec/landed/migrate/WP-610.md`, "Equal texts").
- **What a reference found through a using-declaration refers to** in
  Kiln's table (the using-shadow or its target) decides whether step 4 of
  §10.2 needs to look through it. To be fixed by the first test of
  `crates/slip_digest/tests/spelling.rs` that has one.
- **The written-reference table in the verify parse.** §10.2 needs it
  for every observer that reads a file with an obligation. Its cost on
  the corpus is to be measured with the first run that has obligations.
- **A compatibility declaration that takes the old name** of a relocated
  entity with the same kind and signature (a forwarding function) collides
  with the relocated entity's mapped key. A using-declaration or an alias
  does not (another kind). Supporting the former needs a rule form that
  gives the new declaration a key of its own.
- **Rules match in mapped terms** (§2.1, last point): the false collision
  could be removed by matching on unmapped parents, at the cost of every
  key being computed twice.
- **Created files and pruning** (§5): with the front end's failed lookups
  recorded per observer (a request to Kiln, with KF1), an observer could
  stay `unchanged` when the overlay creates files it could not have found.
- **Warnings.** A new warning in the post-image is information about the
  edit but not a difference of the program. Whether a run may be asked to
  treat it as a finding.
- **Memory and the estimate.** Step 4 can hold a parsed or restored pre
  unit alongside the post unit (§5.2). `spec/exec.md` §6 takes rule 1
  from the latest record of the same phase, so the first verify round
  falls back to rule 2. Whether the first-round estimate should also
  use the observer's map peak remains open.
- **Where a node ends.** A trace has marks for where nodes begin (§6.1).
  With an end offset per node the site would be the innermost node that
  contains the first differing byte, which is exact; it costs a second
  hook at every dispatch point of the walk.
- **`used` by list.** A verdict's `used` is a list of keys; the report
  cannot tell which exemption list prevented the finding when a key is in
  two (§7.1). A `Verdict` field per list at the next change of the
  section.
- **A round's parameters are recorded in part.** Since M2 a verify
  shard's `binding` names the `Declared`, the overlay and the round of
  the pre shards (§9.1), and a transform's run takes a round of its own
  (`spec/exec.md` §2). A tree image's roots, `limit` and `locate` are in
  the report only, and a later `slip verify` with the same round number
  replaces the shards. Proposed: the run record's `run` section gains
  them.
- **The tree image rewrites commands** (§5.1). G1, L1, G6, G4 and O2 make it
  safe; how often a word it does not resolve costs an `unverifiable` on
  real build trees is to be seen on the corpus. The overlay (KF2)
  rewrites nothing. Kiln could close the gap L1 still has: name the
  `--embed-dir` directories in the log (lookups of absolute names are
  recorded since Kiln WP-2620).
- **In place.** The identity image compares the tree as it is with the
  map shards, and can only answer `verified` or, through G2,
  `unverifiable`. A copy of the pre-image kept at map time (or the
  overlay, inverted) would give findings.
- **Mapping allocates.** `RuleTable::map` encodes each key's match to
  look it up; with a table that is not empty that is one allocation per
  key of the post-image. To be measured on the corpus with the verify job.
- **`limit` (64) and `locate` (16)** are the defaults for M1; to be
  looked at again with the counts of the first corpus run.
- **Exit status of a `mismatch` that is only indeterminate** (§7): the
  same as any other mismatch. While the walk has areas that are not
  written, that is every observer with a function body.
- **`changed <order>` is coarse.** It exempts every change of
  initialisation order in the translation unit, not only the one a
  declared removal or creation causes. A narrower form (the order unit
  compared with the declared keys taken out of both lists) is to be
  specified.
- **`Finding.key` is optional in the format** and nothing produces a
  finding without one since §4.1 names every finding. Make it required at
  the next change of the section.
- **The `file` of a `changed` finding** can name a group whose copy of the
  key did not change, when that group differs for another key's sake
  (§6). It is the same through groups; a rule that named the group where
  the key's own units differ would need the per-group multiset of the key,
  also exact, at some cost.
- **The kind of a finding for a key with several units** follows the
  differences (§4 step 2): one of two equal copies removed is `removed`,
  and a second, different namespace merged onto a key is `added`. Whether
  a transform author expects to write `removed`/`created` for these is to
  be seen with the first transforms that do it (M3).
- **A derived key with units on one side only** is not a finding even when
  the other side has other units of that key (§4 step 3). Two different
  units of one derived key in one image are a collision and so
  indeterminate (`digest.md` §3.4), which is a finding; the case left is a
  content-keyed derived unit, of which `digest-kinds.md` has none yet.
- **A partial specialisation equal to the primary, removed or added**
  (WP-108, item 3, attempts 3b and 3c). Removing
  `template <class T> struct S<T *> { int a; };` where the primary also
  has `int a` leaves the program the same, and the members of `S<int *>`
  differ: each writes the pattern it was instantiated from, `S<T *>::a`
  on one side and `S<T>::a` on the other (`crates/slip_digest/src/templ.rs`
  `decl_maps`, `instantiated_from`, `:557-562`, for a field and an
  enumerator; `member_spec_info`, `MemberSpecInfo.instantiated_from`,
  `:330-333`, for a member enumeration). The finding is
  `derived_changed`, which nothing can declare: a correct edit the
  verifier rejects. It is kept for now: the verifier errs on the side
  that cannot verify a wrong program. Two ways out are rejected. A
  declared `changed K` must not exempt a derived finding of `K` (step
  3): exemptions are per run, so a `changed box<Mine>::found` would make
  row E11 `bad-6` verify and hide an argument-dependent lookup that
  resolves otherwise in that specialisation in every observer.
  Dropping the pattern's identity from an instantiation's unit needs an
  audit of `digest-kinds.md` §11.4 first: that reference carries the
  facts the instantiated declaration leaves out on purpose (whether a
  default argument exists, initialisers still pending, definitions not
  instantiated), and it is safe to drop only where each such fact, when
  it matters, shows in a derived unit made on use. That would be a
  package of the digest with that audit as its obligation.
