# WP-666 design: name-only declarations are always compared, and what an unrecorded part may publish

Status: design, read-only work. Nothing was built or run for it. Every claim
about behaviour is from reading the named commits; each place where that is
not enough says so and names the measurement that decides it.

Commits read (Slip repository unless said otherwise):

- c2ec40fde  WP-602 head (the unit under revisit)
- 4332dca8e  reviewer probes for WP-602
- 2f08a682f  WP-611 head (every body in a compared unit)
- e4752d5d2  WP-609 head (publication gate)
- adc3a8d5f  programs for WP-643 (probes/611/bodies-without-a-number)
- Kiln 93c1f65b6 (the pin of the WP-602 branch)

Terms. ND = a name-only declaration: using-directive, using-declaration
(resolved or unresolved), namespace alias, using-enum. Local ND = an ND for
which `Walk::is_local` holds (crates/slip_digest/src/keys.rs:211 at
c2ec40fde): it stands in a function body, an initialiser, a closure, or a
type local to one of those. A gap = a place where a stream holds a constant
and a cause instead of what the program says.


## 0. What went wrong, as one class

WP-602 decides whether a local ND gets a unit by asking how its surroundings
were written. `nominee::units` (crates/slip_digest/src/nominee.rs:99-111)
makes units for (a) the declarations the owner's stream met, only when the
owner has a cause (:103), and (b) the declarations of `by_holder[owner]` that
the stream did not meet. `nominee::named` (:34-73) leaves three groups out
before that: a member using-declaration of a local class (:50,
`local::has_shadow_units`, local.rs:1040, a test on the declaration's kind and
context), a declaration whose holding unit is a namespace (:65), and what an
instantiation made (:51). The key is an ordinal under the owner (:118,
`Key::nominee_of`).

Each of the three open findings is one of those conditions being false for a
program nobody listed:

- F4: the closure's owner is a scope or a parameter of a function type, so no
  owner unit asks for the declaration (:65), and `local::lambda_expr`
  (local.rs:1707; the returns at :1722 and :1726) never calls
  `nominee::note_unwritten` (only `local_type` does, :1264 and :1270).
- F10: `has_shadow_units` predicts from a shape that shadow units will be
  written; inside a lambda they are not.
- F11: an ordinal under an owner key is unique only if the owner key is, and
  a repeatable owner's key is not (`units::collides`, units.rs:1794-1806,
  does not count kind 36 as repeatable).

The cure is not a fourth condition. It is to stop asking the surroundings.


## 1. The invariants

Three, separate, with one rule that makes a violation of any of them a named
rejection. They are stated here exactly as the final report quotes them.

INVARIANT N (name-only declarations).
Every name-only declaration that the front end holds for the reader and that
was written in source (not made by an instantiation) is the entity of a kept
unit that is compared exactly: its own unit when it stands at namespace or
class scope, a nominee unit when it is local. The nominee unit exists whether
or not any stream met the declaration, whether or not the unit around it is
determinate, and whether or not the closure or type around it has a number.
Its key is made from front-end records alone and from what the declaration
names; no ordinal and no fact about another stream enters it.

INVARIANT B (bodies; WP-611's, unchanged).
Every body the front end holds for the reader is written by a kept stream, or
the unit that names its type is indeterminate, or `<order>` is.

RULE G (what a gap may publish).
In a reader whose image differs, an `indeterminate` or
`derived_indeterminate` finding is published only when the outcome tier's
account holds for it (verify.md section 4 step 5, R1 to R5). Every other one
is a definite finding that names what was not recorded; it rejects the reader
in both tiers and in every mode. A unit that is indeterminate in one image
only is never accounted. The condition is "no record", so the finding
disappears when the record exists.

COUNT (how N is checked, the way WP-611 checks B).
The walk counts, from the front end's arena and not from its own lists, the
name-only declarations written in source that no kept unit has for its
entity (`digest.nominees.unheld`). If the count is not zero, `<order>` gets
the cause `unaccounted digest/nominee-unheld`, which no account covers.

Why N and B are two invariants and not one. They are about different objects
and have different remedies. N can always be satisfied today: a unit for an ND
needs only the declaration and its targets, which Kiln records (section 4).
B cannot: a body in a closure without a number has nowhere to be written
until WP-643. Tying N to B is exactly WP-602's mistake (the ND was compared
only where its body was). They share the method (count from the arena, hang a
cause on `<order>`) and they share Rule G.

Why the count needs Rule G. At e4752d5d2 a count that trips does not stop a
publication. `bodies::count` (crates/slip_digest/src/bodies.rs:58 at
2f08a682f) adds `BODY_UNHELD` to `<order>` (walk.rs:1774, :2139). No tier
accepts it, but the gate is not a tier: `Definite::holds`
(crates/slip_verify/src/run.rs:399-408 at e4752d5d2) answers `false` for both
indeterminate kinds, and `recorded_differs` (compare.rs:938) needs both images
indeterminate with different digests. An `<order>` with the same unheld body
in both images has equal digests, so the reader is "published, not verified".
With Rule G the cause on `<order>` is a definite finding with the cause's
name, and the counters say how many declarations or bodies it stands for. A
count that trips in the new image only is a one-sided gap on `<order>`, which
is why Rule G has no exception for one-sided gaps and none for `<order>`.


## 2. Where F4, F10 and F11 are closed

### 2.1 The nominee unit, redefined

One nominee unit for EVERY local ND written in source. `nominee::units` no
longer reads `met` or `owner.cause()`; the fields `UnitState.nominees` and
`Walk.pending_nominees`, and `nominee::note` / `note_unwritten`, go away (and
with them the surviving mutant at local.rs:1264: the line no longer exists).
This is also what WP-613's ruled design asks for (a unit for every block-scope
directive and alias, on both sides).

Anchor. The parent of the key is found by a climb over front-end records
only:

1. `e = units::holding_unit(w, d)` (units.rs:1011-1052 at c2ec40fde). It
   already climbs by the declaration's context, by `local::unit_of` (which
   follows Kiln's `Ast::closure_owner` through `owner_of`, local.rs:794-825),
   and by a template parameter's template; it falls back to the context when
   an owner is not one the digest numbers. It ends at an entity that is a
   unit, or at the translation unit.
2. If the key of `e` is made without a cause (`Walk::key`, keys.rs:241), the
   anchor is `Parent::Unit(key of e)`. If it has a cause (a lambda in the
   key, a key cycle: the `requires` and function-type rows of the WP-643
   table show both), continue the climb from the context of `e`.
3. A namespace anchor gives the parent `Walk::parent_in` (keys.rs:912) gives
   a namespace-scope declaration at that place, so the two-view reading of a
   split namespace is the one namespace-scope NDs already have. The
   translation unit gives `Parent::Root`.

The line nominee.rs:65 (no unit when the holder is a namespace) is deleted.
The climb never fails: every ND has an anchor.

Key. `Key { kind: Nominee (36), parent: anchor, name: Name::Content,
disc: Some(digest of the nominee stream) }`, mapped as nominee.rs:118 maps
today. This is the form a namespace-scope using-directive has
(keys.rs:112, :668). `Key::nominee_of(owner, ordinal)` is removed.

Stream. What `local::write_nominee` (local.rs:1052-1081) writes today: the
declaration-kind tag, then for a using-declaration the sorted set of
`strip_shadow(using_shadows)` targets, for an unresolved one the canonical
qualifier and the name, for the others `Walk::write_data_target`. One
addition: a resolved using-declaration whose shadow list is empty and that is
not `using_if_exists` writes its qualifier and name as an unresolved one does
(Kiln documents empty lists for a class-scope `using E::A;` of a member
enumeration, kiln_ast/src/ast.rs:1203 and the note above it); a nominee stream is never an
empty list.

Group. Class declared; file = the file of the ND, as for a namespace-scope
content unit. Not the owner's class and file (nominee.rs:113 ff. copies
them today).

What other streams write at an ND. A declared unit's stream writes the kind
tag and nothing else (WP-613's ruling: the function's digest never writes the
nominee). A derived unit's stream writes the tag, and for a using-declaration
or using-enum the instantiation made, its targets in place as today: that is
the instantiation's answer, and no pattern unit holds it. Directives and
aliases are never dependent: tag only.

Exemptions. One, a front-end fact: the declaration was made by an
instantiation (`templ::made_by_instantiation`, templ.rs:93). `has_shadow_units`
is removed; a member using-declaration of a local class gets a nominee unit
like any other, also where shadow units exist (two exact rows for one change
is harmless).

Collisions. `units::collides` (units.rs:1801-1804) treats kind 36 as a
repeatable kind. With a content key, equal keys have equal digests, so a run
of nominee units is a multiplicity, which verify.md section 4 step 2 compares
as a multiset (two copies, one deleted: `removed`). A nominee unit stays a
part of its anchor for `mark_part_collisions` (units.rs:1708, `is_part`
:1783): if two different entities share the anchor's key, which entity holds
which ND is not known, and the nominee units are indeterminate, which Rule G
rejects. Each `is_part` site that names kind 36 (units.rs:1790,
records.rs:620, query.rs walk_units) keeps it only with a test that fails
when it is taken out; the two surviving mutants there are closed that way or
by removing the arm.

### 2.2 The three findings

F4 (a directive in a closure nothing numbers). Closed in `nominee::named`
/ `nominee::units` by 2.1: the unit no longer depends on an owner asking. All
fifteen probe shapes (4332dca8e,
crates/slip_cli/tests/migrate_run/zz_block_scope_names.rs: eight "closure of a
type", seven "measured by a type") get `removed` and `added` rows of the
nominee unit under the anchor the climb finds. Rule G is the second net: the
unit around such a closure has a cause (`local/closure-owner`,
`local/lambda-in-type`, `local/lambda-in-key`), which no account covers.
Not verified by running: that in each probe the wrong image changes what the
directive names (if in some probe only a use inside the closure changes, N is
silent there and Rule G alone rejects it). The probes decide.

F10 (member using-declaration in a lambda). Closed by removing
`has_shadow_units` from the selection (nominee.rs:50) and from
`write_nominee` (local.rs:1055). All four places of
`zz_a_member_using_declaration_in_a_lambda_that_names_another_base_is_rejected`.

F11 (directive in a repeated assertion). Closed twice over: the anchor of
such a declaration is the namespace (Kiln answers the namespace for a closure
in a `static_assert`, kiln_ast/src/lambda.rs:235-290), not the assertion, so
no key depends on which assertion met it; and the key is by content, so two
equal declarations are a multiplicity and two different ones have two keys.
Two assertions whose own content keys are equal because their closures are
unwritten, with different nominees, no longer meet in one nominee key.

### 2.3 The positions the question names

- Closure in a type at namespace scope (alias, variable, function type,
  specialisation argument, enum base, enumerator, base clause, `static_assert`):
  anchor = what `holding_unit` reaches; where Kiln answers a scope, the
  namespace or class. Coarse and exact.
- Base of a local class in a function: anchor = the function. (Why WP-602
  missed this one was not established by reading; with unconditional units
  the reason no longer matters.)
- Lambda in a lambda: the climb passes both closure types; anchor = the
  outermost owner's unit.
- Template pattern, instantiated or never: the pattern's declaration is in
  the arena either way and has the unit, anchored at the pattern's entity.
  The copies are skipped.
- Discarded branch: outside a template the declaration is in the arena and
  has a unit. In a template the pattern has it and an instantiation makes no
  copy. Compared as written in both cases.
- Explicit specialisation: written in source, anchored at the specialisation.
- Default argument, default member initialiser, template parameter default:
  owner is the parameter, field or template parameter; anchor = the function,
  the field, the template, or the next unit up if that key has a cause.
- C++26 consteval block: a content unit; anchor = the block when its key has
  no cause, else its scope.

### 2.4 The count

`nominee::count`, beside `bodies::count`, over `ast.decls.ids()`: each ND
is one of (a) entity of a kept own unit, (b) entity of a kept nominee unit,
(c) a copy made by an instantiation, (d) none: unheld. A copy is accounted
only when a declaration of (a) or (b) stands at the same front-end location,
so that the one exemption cannot hide a declaration from both the emission
and the count. Counters: `digest.nominees.units`, `.copies`, `.unheld`,
`.indeterminate`, and `.anchor.<kind>` (function, variable, alias, class,
enumeration, field, template, block, namespace, root). `unheld > 0` adds
`unaccounted digest/nominee-unheld` to `<order>`.


## 3. Indeterminate rows

### 3.1 What the gate does today

Read at e4752d5d2: spec/migrate.md "Publication gate (WP-250)" (from line
2963), `Definite` (crates/slip_verify/src/run.rs:356-408),
`migration_definite_rejections` (run/migration.rs:468), verify.md section 4
steps 1 and 5. A reader is rejected for a changed kind, or for an
indeterminate finding where both images are indeterminate and the recorded
part differs. Any other indeterminate finding is evidence: the reader is
published and listed as not verified. A reader in the outcome tier is not
looked at.

Three wrong publications pass that:

- F4: both images indeterminate, the closure is the constant `uv(0)` in
  both, digests equal.
- Program A (`struct Nowhere *p` beside an unqualified `Dep`): the old image
  is indeterminate (`undeclared_local`), the new one is complete. By
  verify.md section 4 step 1 a key indeterminate in either image "takes no
  further part": the recorded part of the two is not compared at all, and
  cannot be, because one digest holds a constant where the other holds a
  type.
- Program B (`Dep (*a)[n]`): both images indeterminate
  (`unsupported TypeView/VariableArray`), the element type is in neither
  digest, digests equal.

### 3.2 The rule

Rule G of section 1. In the code it is one arm: in `Definite::holds`,
`Indeterminate | DerivedIndeterminate => !self.waived`, where `waived` is the
shard's own outcome tier (run.rs:375). `recorded_part_differs` stays as a
detail of the row and decides nothing. The gate's class "published, not
verified" becomes empty for compared readers; `publication.unverified` is
kept and must be 0 at a publishing stop. The row names the finding with the
name the reflection package gives its definite finding (one name, not two),
with the unit and its causes.

Which causes may still be published: exactly those the outcome tier accounts
for, and only under its conditions.

- On a substitution unit (kind 34): `unaccounted substitution/unaccounted`,
  `/diverged`, `/delegation-unlinked`, `/unkeyed`, `/row-miss`.
- On an operand unit (kind 35): `unaccounted kiln/spec-row-miss` under the
  stage 2 conditions, and the inherited pending default.
- On a declared function or specialisation: the matched pending default,
  `unaccounted ParamData/flags-default-arg-pending`, with equal parameter
  lists.
- Always with R4 (the same units, digests and flags in both images, so never
  one-sided) and R5 (the tables are whole, no unclaimed name, no unheld
  instantiation).

Why that is safe and nothing else is: those causes say that the front end did
not record the inside of an attempt that failed or was discarded, on a unit
that is no entity. What the attempt decided (the candidate, the type, the
value) is written by the unit that asked, and that unit is compared. Every
other cause says that a declared unit's own stream, or `<order>`, holds
something that was not written: `unsupported ...` of every word, `error`,
`collision`, `pending ...`, `undeclared_local`, and the `unaccounted` causes
outside the list (`local/numbering`, `local/owner`, `DeclNode/...`,
`digest/body-unheld`, `digest/nominee-unheld`, `substitution/no-account`,
`substitution/outcome`, the sentinel causes of R5). What is not written can
be the name that changed; nothing else in the reader speaks for it.

Agreement with the rule already made for reflection. Yes. That rule
(`unsupported` in a changed reader is a definite finding) is the half of
Rule G for one class word. Rule G states the same thing by account instead of
by word, which also covers the `unaccounted` family: the ones that occur
(substitution causes) are accounted, all others are not. One predicate; the
generalisation should be made where the reflection rule is made, not beside
it.

It refuses F4 (cause not in the list), A (one-sided: R4 fails; and the cause
is not in the list), B (cause not in the list). It does not refuse the
harmless units: on the lib-support slice 129 of 146 edited readers have
indeterminate findings only and all 129 are in the outcome tier (figure given
to this design, not measured by it), so their verdict does not move.

### 3.3 One-sided gaps

Choice: count them always. No exception for a unit kind.

- The argument for the present exception (the other image's digest is
  complete, so the two differ by the constant alone) does not hold. With a
  one-sided gap the two digests differ whether or not anything else does, so
  nothing is known about the recorded part. Program A is the refutation.
- An exception for `<order>` would be wrong in the other direction: every
  fail-closed count hangs its cause on `<order>` (`digest/body-unheld`,
  `digest/nominee-unheld`), and a count that trips in the new image only is a
  one-sided `<order>`.
- The three right images the exception keeps (`skipped_group_17/20/23`,
  crates/slip_cli/tests/migrate_run/derived_rows/order_unit.txt at
  e4752d5d2) have an `unsupported` cause that only the new image's walk asks
  for. They are lost to the reflection rule in any case (an `unsupported`
  cause in a changed reader). If they must be kept, the cure is at the cause:
  ask the question of both walks, or give that cause its own account from a
  preprocessor record that says the group is skipped for the same reason in
  both images. That is the third option (not a gap), applied to one cause
  that has shown itself, and it is not part of this package.

Measurement the implementer reports before building: the number of readers
on the lib-support slice and on each closure (C++17 and C++23) that have a
unit indeterminate in one image only, by cause, by unit kind, and by which
image. Expected on right runs: none except causes one walk alone asks for. A
cause that shows up one-sided on a right image is either such an asymmetry
(fix the question) or a change (the rejection is right).

### 3.4 Program A: rule or record

Both, for different reasons.

The rule (one-sided gaps count) is the cure for the class: it needs no
knowledge of elaborated type specifiers and holds for every cause.

The record is needed so that right programs with such a tag are not rejected
by Rule G (a two-sided `undeclared_local` is not accounted either). Can the
digest write the tag determinately without a new front-end row? Probably yes.
The two images already differ in the row the digest reads: the type of `p`
is `TypeView::Record(d)` with `d` a tag local to `h` before, and
`mason::Nowhere` after (types.rs:640-643, `write_ref`). The only thing missing is
a number for `d`: `Numbering::type_of` (local.rs:115 at e4752d5d2) answers
`UndeclaredLocal` because the numbering walk records types at declaration
statements only (`local_type`, local.rs:1180-1199), and in numbering mode
`write_ref` returns at once (module note, local.rs:6-21), so a tag declared
by being named is never met. Proposal: after the numbering walk of an owner,
append to its numbering, in the front end's declaration order, the tags whose
owner is that owner (`owner_of`), that the walk did not record, that are no
closure and that have no definition in the reader. Such a tag has no body and
no members, so nothing stays unwritten. A tag that has a definition or is a
closure and was not met stays `undeclared_local`: that one has a body no
stream writes (WP-643's subject).

Not verified: that Kiln gives the tag of `struct Nowhere *p` the function (or
a declaration in it) as its context, so that `owner_of` reaches `h`. One
digest test on program A's old image decides: `llvm::h` has no cause and its
stream holds `local(0)`. If the tag's context is not the function, the
request in section 4 (K2) is the cure instead.

### 3.5 Program B

No request and no design: the front end records the element type and the size
expression (`TypeView::VariableArray { elem, size }`), and types.rs:627-630
at e4752d5d2 ignores both. Write them as the arm below it does for
`DependentSizedArray` (:631-635). That is WP-644's content.

### 3.6 The price, as measurements

Given to this design: lib-support slice (C++17), 18,508 findings, all
`unaccounted substitution/...`; 129 of 146 edited readers indeterminate only,
all 129 by outcome; no `unsupported` cause in the slice or the support closure
(C++17 and C++23). So Rule G moves no verdict on the slice. Not known: the
closure's readers with an `unaccounted` cause outside the account, and
anything on C++20 and later code with lambdas in unevaluated operands (the
fifteen positions of the WP-643 table are all rejected by Rule G until
WP-643 writes them).

The cost has a cliff: a rejected reader that pinning cannot repair is frozen
and its inputs rolled back (migrate.md gate steps 3 to 5), and a pin does not
make a record exist. One unaccounted cause in a header many readers include
rejects them all. The answer to a non-zero count is the record for the cause
with the highest count, not a weaker rule.

To report before and after, on the slice and each closure, in both modes:

- M1: readers with an indeterminate finding no tier accepts, by cause and
  unit kind (today these are the `publication.published_not_verified` rows
  and their `causes`). This is Rule G's price.
- M2: the one-sided count of 3.3.
- M3: moved % of owned, wrong, readers rejected, readers frozen.
- M4: `digest.nominees.*` of 2.4, and the number of local NDs that at
  c2ec40fde have neither a nominee unit nor a determinate stream writing them
  (the population of F4 and F10 in real code).
- M5: `undeclared_local` causes, split by "tag without a definition" and the
  rest.


## 4. Kiln records

Read, all present at 93c1f65b6:

- the arena and each declaration's kind, context, lexical context and
  location (`ast.decls`);
- `Ast::closure_owner` (kiln_ast/src/lambda.rs:257), total, with
  `closure_owner_default`; covered through PCH and module images by
  kiln_parse/tests/closure_owner.rs;
- `Ast::using_target` (ast.rs:1177), `resolve_alias`, `using_shadows`
  (:1203), `strip_shadow`, `using_qualifier` (:1340);
- `spec_info`, `member_spec_info` (instantiation kind of a declaration);
- the record of a class (whether it has a definition);
- `TypeView::Record`, `TypeView::VariableArray { elem, size }`.

Invariant N needs no new record. Rule G needs none.

K1 (not blocking; belongs with WP-643). Node: a closure type. Question:
which declaration's text holds its lambda-expression. Today
`Ast::closure_owner` answers the scope (namespace, class, translation unit)
when the lambda stands in a `static_assert`, an enumerator's value, an enum
base, a base clause or an alignment of a class, an argument of an explicit
specialisation or explicit instantiation, or a parameter of a function type
inside an alias, variable or field declarator. Asked: the innermost
declaration whose text holds it, in those places too. In a pattern: the
pattern's declaration. In an instantiation: the instantiation of the
pattern's owner, as today. Same answer from a PCH or module image. Second
use: any transformation that moves or claims a declaration with what its text
holds (move a declaration to another file, per-declaration ownership), and
WP-643's numbering. Effect here: anchors become finer in both images alike;
nothing in N waits for it.

K2 (conditional on the test of 3.4 failing). Node: an unqualified elaborated
type specifier. Answer: `Declared(d)` or `Found { found, route }`, the row
`ElaboratedUse` already has for namespace-scope tags (kiln_ast `written_refs`,
ns_lookup.rs), kept for block-scope occurrences and inside instantiations,
stored with the tree and readable by declaration or type location, not only
as transient evidence. In a pattern: the pattern's occurrence; in an
instantiation: the instantiated one; same through a PCH. Second use: a class
rename has to know whether `struct N *p` declares a new tag or names the
class being renamed.


## 5. One package or several

Several. They touch different crates and have different stop rules.

P1. Rule G (crates/slip_verify, spec/migrate.md section 8, verify.md): the
one predicate, the one-sided clause, the row name. In the package that makes
the reflection rule if that is not yet submitted, else directly on top of it.
First, because it closes F4, A and B as publications today, and because the
counts of N and B stop nothing without it.

P2. WP-666, Invariant N (crates/slip_digest: nominee.rs, local.rs,
units.rs, walk.rs; spec digest-kinds 3.1 row 36 and 11.12, digest.md 3.4).
It replaces WP-602's attribution; whether as WP-602's rework on its branch or
as its successor is a tracker decision. Independent of P1 in code; lands
after or with it.

P3. Records the front end already has (small): the variable-length array
arm (WP-644) and the tag declared by being named (3.4). Parallel to P2.

P4. WP-643 (closures in the fifteen positions get numbers and streams;
request K1). After P2. Interface with P2: (i) the anchor climb of 2.1 is the
one place that answers "which unit is this local declaration under"; WP-643
adds no second one, and when it numbers a closure or Kiln refines an owner,
anchors refine in both images without a change in P2 (expected names in P2's
tests for those positions change; rows and kinds do not); (ii)
`digest.nominees.unheld` is 0 before and after WP-643, `digest.bodies.unnumbered`
falls with it; (iii) what is in an unnumbered body other than NDs is
WP-643's, and Rule G rejects it until then.

P5. WP-613 (alternates and nomination pairing for block-scope directives
and aliases) builds on P2's units: same key form as the namespace-scope
directive, so `ns_refs::whole_unit` (ns_refs.rs:1312 at c2ec40fde) makes
the alternate key the same way. It rebases onto P2. P2 itself adds no
alternate and no pairing; until WP-613 a block-scope directive left at a
dependency's part is a rejection (a lost move, counted).


## 6. Stages of P2

Stage 0, evidence, no behaviour change. Counters M4 and M2 in a measuring
build; report on the conformance programs, the slice and the closures. Also
confirm the anchor each F4 probe gets. Stop if any ND has no anchor (the
climb is claimed total) or if anchor kinds differ between the two images of a
right run.

Stage 1, the unit. Anchor, content key, stream, group; delete the
conditions and the noting machinery; streams write the tag only (declared)
or tag and made targets (derived). All of WP-602's tests at c2ec40fde
(verify_wrong_images/block_scope_names.rs, migrate_run/block_scope_names.rs)
and the reviewer's `zz_` probes at 4332dca8e become permanent tests without
the prefix, with expected rows updated to the new names.

Stage 2, collisions and parts (`collides`, each `is_part` site).

Stage 3, the count and the `<order>` cause.

Stage 4, measurements M3 and M4 after, CI cost head against main per step
and per test binary.

Wrong twins and mutants, one set per clause (each mutant must fail a named
test):

- Unconditional: a determinate function whose block-scope directive names
  another namespace in the new image and through which nothing is looked up.
  Rows: `removed` and `added` of the nominee unit only, the function
  unchanged. Mutant: units only when the owner has a cause.
- Anchor climb: the fifteen F4 shapes. Mutants: no unit when the holder is a
  namespace; stop at an entity whose key has a cause; skip the closure-owner
  step.
- No shape exemption: F10's four places times two answers. Mutant: put
  `has_shadow_units` back.
- Content key: F11, plus two equal assertions of which one changes its
  nominee, plus the right image of two equal assertions (accepted, no
  finding). Mutants: ordinal in the key; kind 36 not repeatable.
- Empty shadow list: a using-declaration with no shadows whose qualifier
  names another enumeration in the new image. Mutant: write the empty list.
- Copies: a pattern instantiated once before and twice after for a harmless
  reason, right image accepted. Mutant: drop the instantiation test. And a
  dependent using-declaration in a local class of a template whose
  instantiation finds another base member: the derived row. Mutant: tag only
  in derived streams.
- Count: remove one ND kind from the emission and not from the count:
  `unheld` is its number and `<order>` has the cause. Mutant: count from the
  emitted list; mutant: accept a copy with no held declaration at its
  location.
- Group: an ND in an inline function of a header read by two readers, one of
  which is outside the compared groups. Mutant: the owner's file.
- Tag only: a directive that becomes an alias of the same namespace
  (`zz_a_directive_that_becomes_an_alias_is_rejected`). Mutant: no tag.

Rule G's twins (P1): F4's probes, A, B before P3, a one-sided `<order>`
cause made by a test count, and the right images of the outcome tier
unchanged. Mutants: the arm back to `false`; one-sided excepted; `<order>`
excepted.

Stop rules: any right image of the slice or a closure that gains a nominee
`removed` or `added` row other than the known dependency-part case stops the
package with the row reported (it means a nominee reading is not mapped as a
namespace-scope one is); `digest.nominees.unheld` above 0 on any corpus
reader stops it; two review rounds with a wrong answer, or one in a clause
claimed closed, goes back to design, as the project rule says.


## 7. Limits, stated

- Position. A nominee unit says which ND stands under which anchor, not
  where in it. Two NDs of one anchor that swap places, or two anchors of one
  key (two equal assertions) that swap an ND, compare equal as a multiset.
  The effect of position is in the lookups made through the declaration,
  which their own units write; where those are in an unwritten body, Rule G
  rejects. Ordinals were rejected because an ordinal depends on what a stream
  met and on the reader.
- Coarse anchors. Where Kiln answers a scope, the anchor is the namespace or
  class, not the declaration that holds the lambda. Exact, but the row names
  the scope. K1 refines it.
- Uses. N compares the declaration. What is found through it is compared
  where the use is written; in an unnumbered body nothing writes it (WP-643),
  and Rule G rejects the reader meanwhile.
- A directive left at a dependency's part of a split namespace is rejected
  until WP-613 (lost move, counted). A split namespace is still one entity
  (verify.md section 8).
- Instantiated copies of dependent using-declarations are compared only in
  the derived unit's stream, when that stream meets them.
- Rule G's price outside the slice is not known (3.6), and its cost is a
  cliff per cause.
- Not established by reading: why the local-base probe escaped WP-602;
  whether every F4 probe changes the nominee itself; the context Kiln gives a
  tag declared by being named; whether the numbering appended in 3.4 meets
  any check of `local_type` that assumes walk order (the check at
  local.rs:1218-1223 at e4752d5d2 runs at declarations only, which such a tag does not
  have). Each has its deciding test named above.
