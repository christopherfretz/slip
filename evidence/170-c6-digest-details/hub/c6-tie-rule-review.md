# C-6 tie rule: design review (2026-12-13)

Scope: the rule that replaces S6 candidate-set ties (kind 35) with ties to
selected candidates only (WP-425, prototype `c35f77916` on control
`d951e8065`, Kiln draft `fdcf66c97`). Read-only review: no build, no run.
Paths below are relative to the Slip checkout unless they start with `kiln/`
(Kiln at `fdcf66c97`) or `llvm/` (the corpus, `include/llvm/...`).

## 0. Verdict

"Tie only to selected candidates" is sound for one of the jobs
definition-time ordinary lookup does, and the prototype applies it to all of
them. The lookup at the template definition does four separate things:

1. It supplies candidates to overload resolution at each instantiation.
   Selections are evidence for this job, and only for this job.
2. It decides how the tokens parse (template-id recognition, and whether the
   name is a function at all).
3. It decides whether argument-dependent lookup runs at all.
4. For a site that argument-dependent lookup cannot reach, it is the whole
   binding.

The prototype also reads "Complete with zero rows" as "nothing selected, so
no tie". Zero rows is the absence of evidence. Both measured failures (the
`read<>` clang rejection and the `declval` row) are at sites no observer of
the run instantiates. Neither `readNext` nor `enumerate` is used in
`lib/Support`.

The revised rule (section 3) keeps the selection idea for job 1 and adds a
certificate or a kept tie for jobs 2 to 4. It also separates witnessed sites
(some observer recorded a selection) from unwitnessed ones. Unwitnessed
sites hold their ties by default.

One structural point decides the yield (section 4): ties percolate. One
site that keeps its whole candidate set on a popular operator re-links that
operator's family. So the number of rows in each "must keep" class says
little; only a fold counterfactual per class does.

## 1. Is selection-only sound, and what else does the lookup do

### 1.1 The core claim and its premises

[temp.dep.candidate]/1: for a dependent call, ordinary unqualified lookup
finds declarations from the definition context only; the instantiation
context contributes through associated namespaces only. So for a site with
definition set `S`, and for instantiation `i` with ADL set `A_i`, the
outcome is overload resolution over `S ∪ A_i`. After the move the sets are
`S'` and `A'_i`.

Claim: the outcome of instantiation `i` is unchanged if

- (a) its winner is still in `S' ∪ A'_i`,
- (b) `S' ∪ A'_i ⊆ S ∪ A_i` (same entities under the move, no gains),
- (c) the lookup has the same form (jobs 2 and 3 below).

Proof: the best viable function is better than every other viable function
([over.match.best]/2). It stays so in any subset that contains it. A call
with no viable candidate has none in a subset either.

Three premises are not covered by "the selected candidate stays tied":

- **Gains (b).** Ordinary lookup stops at the first scope that declares the
  name. When every candidate in that scope leaves the holder's view, lookup
  continues outwards and finds declarations that were hidden: the new root's
  existing members, the enclosing namespaces, the global namespace. This is
  what the fixture shows with a global `read`
  (`crates/slip_cli/tests/migrate_run.rs:3044`). It applies to operators too:
  an `operator==` in an inner namespace hides the outer ones.
  It also happens to a holder that stays when its hider moves.
- **Failed resolutions.** An ambiguous call inside a SFINAE context is a
  substitution failure. Removing one of the ambiguous candidates makes it
  succeed, and another overload becomes viable. No row records this today
  (`kiln/spec/ast.md` §18.9.3: a failed substitution produces no
  specialisation rows).
- **Coverage.** Complete must mean every substitution that reached the name.
  Kiln's definition says so (`kiln/spec/ast.md` §18.18 "Complete"), with the
  known alias hole open.

Given (a), (b), (c) and an ambiguity guard, the rule is sound for every
instantiation the run performs. For instantiations the run does not perform
there is no outcome, and the rule proves nothing about them.

### 1.2 Every role of the definition-time lookup

| # | Role | Standard | Disposition |
|---|---|---|---|
| 1 | Candidates for overload resolution | [temp.dep.candidate]/1 | Certifiable: WP-5165 selections give (a); the new projection certificate KR-A gives (b). Tie to selected candidates stays. |
| 2 | Template-id recognition, `name<` | C++17 [temp.names]/3: `<` opens a template-argument-list only after lookup finds a template. C++20 adds: or finds only functions, or nothing (P0846) | Certifiable: WP-5243. In C++17 at least one template of the set must stay findable. "Nothing found" is not admissible before C++20: clang accepts it as an extension with a warning, the standard does not. Per observer, because dialects differ per compile command. |
| 3 | Whether the name is a function at all | [basic.lookup.argdep] (C++17 /3): if ordinary lookup finds a class member, a block-scope function declaration, or anything that is not a function or function template, ADL does not run | Certifiable by KR-A (shape of `S'` equals shape of `S`). A hidden outer variable, type or class template of the same name must not become visible. Class members and block-scope declarations travel with the holder's text: no concern. |
| 4 | Sole binding where ADL cannot reach | No argument (`declval<Iters>()`), or no type-dependent argument (`read<value_type, alignment>(memory, endian)` at `llvm/Support/Endian.h:70`, where `memory` is `const void *`), or the name is not called (`&f<T>`, `f<T>` passed as an argument) | Must keep unless witnessed. Needs a Kiln bit (KR-B): Kiln's `FOUND_ADL` is set from the call syntax (`kiln/crates/kiln_sema/src/written_refs.rs:908`), so it is set for `declval<Iters>()`. |
| 5 | Hiding between namespaces | [basic.lookup.unqual]; [namespace.udir]/2 | Certifiable by KR-A (no gains). This is the non-local part: it depends on where every candidate of the innermost scope lands. |
| 6 | Using-declarations | [namespace.udecl]; default arguments come with the declaration, [dcl.fct.default]/9 | The candidate's unit is the using-declaration (already so, `holds.rs:834`). A shadow whose target is outside the migrated namespaces (`using std::declval`, `llvm/ADT/STLExtras.h:676`) must keep its tie: verify never accepts losing such an element (`spec/verify.md` step 2r, `scoped == 0`). |
| 7 | Using-directives | [namespace.udir]/2: members appear in the nearest namespace enclosing both the directive and the nominee | Unchanged: kind 7 `ord_udir` rows keep found, directives and holder together (`holds.rs:914`). After a split the "nearest enclosing namespace" becomes the global one, so hiding changes. Keep these ties in v1. KR-A could release them later. |
| 8 | Non-dependent names in a template | [temp.nondep]/1: bound at the definition | Not kind 35. They are resolved rows: requalified or held by kind 7. One side effect: C-6 frees more holders, so more of these sites meet the requalifier's gates. |
| 9 | Class-member versus namespace lookup | [temp.dep]/3: dependent bases are not searched, at the definition or later | Not a concern. Kiln records no set when a member or block-scope declaration resolves the name (`kiln/spec/ast.md` §18.12.2). |
| 10 | Default arguments | [dcl.fct.default]/9; [temp.inst] (instantiated on use) | Of the callee: not a concern. A site written inside a default argument, default template argument, noexcept-specifier, member initialiser or a member function of a class template is instantiated lazily. Coverage is per site, so such a site is often unwitnessed while its template is used. |
| 11 | Operator lookup | [over.match.oper]/3.2: non-member candidates come from unqualified lookup, member functions ignored; member and built-in candidates do not depend on the context | Same as rows 1 and 5 for the non-member set. An operator never loses its form: built-in and member candidates remain. |
| 12 | Rewritten comparisons (C++20) | [over.match.oper]/4: an `operator==` is not a rewrite target when a matching `operator!=` is found in its namespace | Certifiable by KR-A. Kiln already checks this for non-dependent operators (`kiln/crates/kiln_driver/src/requal/operator.rs:9-14`). An `operator==` and its matching `operator!=` must not split. |
| 13 | ADL and "Both" routes | [basic.lookup.argdep] | A selection found by both routes survives if either route does. Kind 7 already has that liveness rule (`spec/migrate.md` §4.3 S4). The prototype keeps the ordinary tie for Both. Keep that in v1 and count the rows. |
| 14 | ADL gains | The associated namespace of a moved type is the new root, with its existing members | Existing limit of verify (`spec/verify.md:4188`, `scoped = 5`). KR-A reports it per recorded row; no new tie. |
| 15 | Failed resolutions in SFINAE and requires-expressions | [temp.deduct]/8 | No viable candidate stays so under "no gains". Ambiguity needs a guard: WP-5165 must answer Incomplete or list the ambiguous candidates. |
| 16 | Validity without instantiation | [temp.res]/8: ill-formed, no diagnostic required, when no valid specialisation can be generated | An unwitnessed site of row 4 that loses all its candidates makes the template unusable. This is the `declval` row. Keep the tie. |
| 17 | Lookups that have no ordinary part | range-for `begin`/`end`, structured-binding `get`: ADL only | No set, no kind 35 row. Not a concern. |
| 18 | Mangling | An unresolved name in a signature is mangled by name, not by candidates | Not a concern once the parse is certified (row 2). |

Summary: roles 1, 2, 3, 5, 12 are certifiable with Kiln records. Roles 4,
6 (outside shadows), 7 and 16 keep ties. The rest are not a concern.

### 1.3 Witnessed and unwitnessed sites

A site is **witnessed** when some observer of the run has at least one
selection row in its group, and **unwitnessed** when every observer answers
Complete with no row.

For a witnessed site the release is checked twice: by the certificate before
the edit, and by verify after it (step 2r requires equal selection rows in
both images, `spec/verify.md:2264-2271`).

For an unwitnessed site nothing can be compared. In a closed world the
program has no instantiation of it, so releasing its ties changes no
outcome. But the definition set is the only binding such a site has, and
templates with unwitnessed sites are common in any codebase (member
functions of class templates are instantiated only when used). The
implementer's `declval` evidence settles the default: zero selections must
not be read as "no tie needed". An unwitnessed site holds its ties unless a
named policy releases it (section 3.4).

Verify already draws the same line: an unwitnessed changed pattern is
`pattern_unwitnessed` residue, which the closed-world premise lets pass at
the outcome tier while listing it (`spec/verify.md:4180-4183`, WP-420).

## 2. The measured findings

| Finding | Class (section 1.2) | Why | Evidence that confirms it |
|---|---|---|---|
| `read<>` at `Endian.h:79:20`, clang rejects `Memory.cpp` | Rows 2 and 5, at an unwitnessed site | `readNext` is used nowhere in `lib/Support`. Zero rows dropped both ties. With both `read` templates left behind, lookup falls through to the global `read` of `<unistd.h>`, a non-template function, so `<` is less-than in C++17. | WP-5243's record at the site: basis "lookup found templates", set = the two `read` templates (`Endian.h:58`, `:69`). The coverage dump: Complete, rows=0 in all 151 observers. The projected lookup in `Memory.cpp` finds `::read`. |
| `declval` rows (3 changed, `STLExtras.h:2213`) | Rows 4 and 6, at an unwitnessed site | No argument, so no ADL. The only candidate is the shadow of `std::declval`, outside the migrated namespaces. Verify's refusal is correct. It is not fallout of the alias hole: `enumerate` is not used in `lib/Support`. | Already supplied by the implementer: found is a `UsingShadow`, ordinary route through the original namespace, Complete with specs=0. With a witness the selection has an Ordinary route and the tie is kept. Still to check: the stay reasons of `EnumeratorTupleType` (which stayed) and of the using-declaration (which moved). |
| `PointerIntPairInfo`: 1 changed, 2 removed, 2 added | Not a lookup change. A verify gap. | The two `static_assert`s (`llvm/ADT/PointerIntPair.h:169`, `:172`) hold dependent `<` and `<=`. A `static_assert` is a content-keyed unit (`spec/digest.md:1426`). Its content includes the operator's definition set. The set changed, so the key changed: removed plus added instead of a relaxed pair. Step 2r needs exactly one unit per key (`spec/verify.md:2208`). The class is `changed` because its member list holds those keys. | The digests of the removed and added units differ only in the operator set payload. The selection rows of every `PointerIntPairInfo` specialisation are built-in in both images. If instead the keys differ only in the namespace prefix, it is a key-mapping defect and a different fix. |
| 4 DeclRefExpr sites (StringMap, DenseMap, SmallPtrSet comparisons, Parallel) | Most likely row 5 or row 11: dependent `==`/`!=` set sites that step 2r refused | The reported node is probably the operand written just before the set payload. Refusal causes, in order of likelihood: a gained element that never passes (a stayer or a hidden outer declaration, `scoped` 3, 4 or 1 without the hider proof), or a site that is not admitted (`digest.relax.sites.not_admitted`). | Per pair: the `RelaxedSite` records with pre and post elements and their `scoped` class. If a pair has no set site at that node, compare the DeclRefExpr's entity key and found declaration. A differing entity there is a non-dependent binding change, a real `changed`, and a missing tie of another rule (kind 7). That case must be reported before anything else. |
| 19 declaration-stream rows (ScopedPrinter 8, STLExtras 5, CommandLine 2, YAMLTraits, simple_ilist, ilist, StringSet) | A mixture, mostly cascades | Three expected groups. (1) Dependents of a direct row, as `zip_enumerator` and its inherited-constructor using are of the `declval` row. (2) Set sites step 2r does not admit: no ADL flag, an unevaluated operand in a generic lambda, a lambda's requires-clause (`spec/digest.md:2423-2437`). (3) Hiding release in nested namespaces (`llvm::cl`, `llvm::yaml`, `llvm::detail`), where a small inner set hides outer overloads. | The same per-pair dump, plus the step 2r refusal reason, plus the unit's multiplicity. Verify does not report these today. |
| 11 derived rows (BitmaskEnum match and deduction 2, libstdc++ `__and_fn` 3, operand rows 6) | Consequence, not cause | A holder that no longer sees the BitmaskEnum operator templates no longer attempts their deduction, so `is_bitmask_enum<E>` and the libstdc++ helpers it instantiates disappear. Verify accepts a lost candidate's failed attempt only when every unit of the holder is equal or accepted (`spec/verify.md:2369-2388`). The holders are among the changed rows. | Each derived finding's attempt key leads to a place whose holder unit is in the changed list. They should vanish when the direct rows do. |

### 2.1 `YAMLParser.cpp:608`: "reference to 'yaml' is ambiguous" (SupportTests run)

This is not a C-6 tie issue. It is a gap in the planner and requalifier
(the directive pairing U1 and the written-name pass) that C-6 exposes.

What happens. The file has `using namespace llvm;` and `using namespace
yaml;` at file scope (`lib/Support/YAMLParser.cpp:38-39`) and the
out-of-line definition `bool yaml::dumpTokens(...)` (line 608). The plan
pairs the first directive (`using namespace ::mason;`) and writes the guard
stub `namespace mason { namespace yaml { } }`. From then on the unqualified
leader `yaml` is found through both directives, in `llvm` and in `mason`.
Two namespaces are two entities, so the name is ambiguous
([namespace.udir]/6, [basic.lookup.qual]).

Why it is not kind 35's business:

- The failing name is a resolved, non-dependent namespace leader in a
  declarator-id. Kind 35 describes definition sets of dependent calls.
- No tie between a holder and a candidate expresses "this namespace exists
  on both sides in this translation unit". Keeping all of `llvm::yaml`
  together would hide the defect, not fix it: any other reason for a split
  brings it back.
- WP-406's argument for paired directives, "the found set after the edit is
  the image of the one before, element for element"
  (`spec/landed/migrate/WP-406.md`), holds for functions, where the two
  sides merge into one overload set. It does not hold for the name of a
  namespace that the plan splits. Kiln's own text says so: "An empty
  namespace can still introduce an ambiguous qualifier through an import of
  its enclosing namespace" (`kiln/spec/ast.md`, "Guarded nested namespace
  imports (WP-5231)", line 4758 on).

Why C-6 exposes it: in the control run `llvm::yaml` stayed whole in these
units, so no `mason::yaml` existed and clang rejected nothing. C-6 frees
members of `llvm::yaml`, the namespace splits, and every unqualified `yaml`
leader under a paired `using namespace llvm;` becomes ambiguous.

The Kiln record that certifies a written leader: WP-5231, already on Kiln
main and in this draft. `RequalSession::retained_namespace_lookup(row)`
(`kiln/crates/kiln_driver/src/requal.rs:311`) replays a written namespace
qualifier, alias target or unqualified namespace member at its site in the
split alternative (with or without the guard stub) and reports, per
component, the scope where lookup stops, the matched namespaces, whether it
is ambiguous and which directives contributed.
`split_nominee_emptiness` (`requal.rs:299`) answers whether the stub is
needed at all. Slip at the control commit calls neither.

The fix, in the requalifier and U1, not in the hold rule:

- Every written namespace leader in a unit that receives a paired directive
  or a guard stub is checked with `retained_namespace_lookup` in the
  alternative the plan chose. This includes the qualifier of a
  declarator-id, a using-directive's nominee and an alias target.
- An ambiguous leader is respelled absolutely for the side its entity lands
  on (`::llvm::yaml::dumpTokens`), through Kiln's declarative replacement
  query because it is a declarator-id. A leader that cannot be respelled
  (macro text, read-only text) refuses, and the refusal keeps the directive
  unpaired or pins the movers that needed the pair.
- The post-image parse is the backstop: Kiln's "reference is ambiguous"
  diagnostic at a written leader refolds the unit (what -191 does for the
  nested yaml pair).

This is the scope of the parked package -197 (waiting on the WP-5231 pin,
-201) with -191 as the judge. For C-6 it is a landing dependency, not a
design change: C-6 multiplies namespace splits, so it is not measured for a
verdict or landed before the leader check is in. If Kiln's record turns out
not to cover the declarator-id qualifier role, that is a Kiln request with
this file's three lines as the repro.

The census cannot be classified further from "first differing digest node".
Verify must report, per refused relaxed pair, the set sites with pre and
post element keys, their `scoped` class, the refusal reason and the selected
declarations (work item V-1 in section 5).

## 3. The revised C-6 rule

Principle: plan and verify use one predicate. A kind-35 tie is dropped only
where verify's closed-world step 2r accepts the resulting change of the set
and Kiln certifies the parse and the lookup form. Slip derives none of this
itself: no lookup, no ADL reasoning, no token reading. A missing fact is a
Kiln request.

### 3.1 Preconditions (unchanged from the prototype)

All ties are kept unless the plan is closed-world, every observer of the
plan produced a usable survey, nothing is frozen and no observer is
incomplete (`crates/slip_cli/src/migrate_run.rs:342`,
`crates/slip_reduce/src/fold.rs:1198`).

### 3.2 Per row, at extraction: the first class that applies

A row is (observer, file, site, holder, candidate).

| Class | Condition | Tie | Source of the fact |
|---|---|---|---|
| K1 | The site's coverage is not Complete | keep all rows of the site | WP-5165 `selection_coverage` (as the prototype, `holds.rs:662`) |
| K2 | Verify cannot accept a set change at this site: the template is not defined in owned text; the holder's unit is content-keyed or has no key (a `static_assert`); the site is not an admitted set site | keep all rows of the site | The admission the digest walk already computes (`RelaxedSite`). The extract reads it from the digest output it is given. It does not re-derive it. |
| K3 | The candidate is selected through an Ordinary or Both route by some row of the site's group | keep this row | WP-5165 selection rows (as the prototype, `holds.rs:833`, `:889`) |
| K4 | The candidate is a using-shadow whose target is outside the migrated namespaces | keep this row | Kiln `FoundDecl.found` and `Ast::shadow_using` (existing) |
| K5 | The site is a template-id whose recognition rests on lookup having found a template, in an observer whose dialect requires that | one row for the site: the holder stays with at least one template of the set | WP-5243 (basis and template set). Written as a kind 7 row with one `ord_ns` route per template. The fold's existing rule "a row is alive if any route is alive" does the rest. No new fold logic. |
| K6 | ADL reach is None or Fixed, and the observer has no selection row at the site | keep all rows of the site | New Kiln bit KR-B |
| R-W | Otherwise, the observer has at least one selection row at the site | releasable, witnessed | |
| R-U | Otherwise (Complete, zero rows) | releasable, unwitnessed | |

The fact that carries this (the prototype's kind 38,
`crates/slip_model/src/migrate.rs:81`) changes from "rows shown unselected"
to one class per kind-35 row, with the reason for a kept row so that the
census in section 4 is a by-product.

### 3.3 In the fold

Per (file, row), over all observers that contribute it:

- any K class from any observer keeps the tie (as today: a surviving
  contribution keeps the hold);
- all R, with at least one R-W at the row's site from some observer: the tie
  is dropped (witnessed in the run; the cross-observer witness verify also
  uses, `spec/verify.md:4177-4180`);
- all R-U: the tie is kept, unless the policy of section 3.4 releases it.

A site in the reinstated list (section 3.5) keeps all its rows.

### 3.4 Unwitnessed sites

Default: hold. This is the fail-closed reading the `declval` evidence asks
for. It also makes the rule robust against a Kiln coverage hole that answers
Complete with rows missing: such a hole can then hide a selection only at a
site that still has other rows.

Stage 2, off until measured and agreed with the operator: a policy
`release-unwitnessed` for **operator sites only** (`RefRole::Operator`),
under the effective closed-world premise and the certificate of 3.5, with
every released site listed in the plan report and as `pattern_unwitnessed`
in verify. The reasons for the boundary:

- An operator expression keeps its form whatever the non-member set is:
  built-in and member candidates remain ([over.match.oper]/3). A named call
  can lose its only target (`hex(Value)` in ScopedPrinter, `read<>`).
- A non-member operator must take a class or enumeration parameter
  ([over.oper]/6). A lost candidate that lives with that type stays
  reachable by ADL for arguments of that type. The remaining risk is a call
  that reaches it only through a conversion from a foreign type.
- The component's spine is operator sets with dozens of candidates
  (HANDOFF: 4263 internal S6 edges; the chains run through `operator&`,
  `operator|`, `operator*`). The replay of section 4 must confirm this.

Unwitnessed named-call sites always hold. For them the definition set is the
intended binding.

What the policy costs: a template nobody instantiates may bind differently
when someone instantiates it after the migration. No program outcome of the
migrated code changes. This is the same limit verify documents for
unwitnessed patterns. It is the operator's decision, in plain words: "may
dead template code change which overload it would pick, if it compiles and
is listed?"

### 3.5 The certificate for a split site

A site is split when a released row has its holder and its candidate on
different sides under the round's stay set. Every split site is checked in
every observer that sees it, by two channels. Either one puts the site in
the reinstated list, a new basis part keyed (file, site). The next fold
keeps all rows of a reinstated site. The list only grows, so the loop ends.

- **Before the edit (prediction):** Kiln KR-A, in the plan workers that
  already hold a projection session (`crates/slip_cli/src/worker.rs`,
  `map_shard_migrate_plan`). Anything but admissible reinstates the site.
- **After the edit (judge):** a step 2r refusal at a released site, and any
  post-image parse failure located in a holder with a released site.

Fail-closed defaults:

- Until KR-A is on the pin, only the judge runs. That is acceptable for
  witnessed sites, because verify compares their selections. It is not
  acceptable for stage 2: `release-unwitnessed` requires KR-A.
- Until WP-5243 is on the pin, every template-id site keeps all its rows
  (K1-like). The prototype must not ship without it.
- Until KR-B is on the pin, every named-call site with no selection row in
  the observer keeps all its rows. K6 then covers more than it needs to.
- A site Kiln cannot answer for (modules, macro state unknown, no evidence)
  is reinstated.

### 3.6 Kiln records and queries

**Existing, sufficient as they are:** `found_at_definition`,
`pattern_ord_routes`, `route_udirs`, `shadow_using`, `text_owner`
(`kiln/spec/ast.md` §18.12, §18.16).

**WP-5165 (in review). Add these DONE cases:**

1. The partially-discarding alias (`First<int, void(typename T::a)>`) is not
   Complete with zero rows. Already open.
2. Stated and tested: Complete with zero rows means no substitution of the
   unit reached the name. Slip reads it as "unwitnessed", never as "nothing
   selected".
3. A substitution that reached the name and failed there by ambiguity
   (`decltype(f(t))` with two equally good definition candidates) answers
   Incomplete, or leaves a typed row listing the ambiguous candidates.
4. A substitution that reached the name and found no viable candidate: say
   which it is (a typed row, or documented as "no row, Complete").
5. A selection found through a using-shadow reports the shadow as its found
   key, with route Ordinary or Both.

**WP-5243 (defined). Add these DONE cases:**

1. C++17, nothing found: not admissible. The basis "assumed" is valid from
   C++20 only.
2. C++17, only a non-template function found (the `::read` shape): not
   admissible. C++20: admissible, and the gain is reported.
3. The record exposes the template set with routes, so Slip can write the K5
   row without a session.
4. A template-id that is not called (`&f<T>`, `g(f<T>)`) and an
   operator-function template-id (`operator+<T>(a, b)`).
5. Per observer: the answer follows that compile command's dialect.

**KR-A (new): the as-written certificate for a dependent pattern site.**
Today the as-written check refuses every dependent row with `DependentName`
(`kiln/crates/kiln_driver/src/requal/operator.rs:56`). Kiln already has the
rule for non-dependent operators, "selected ⊆ after ⊆ before" plus
`operator!=` suppression (same file, lines 9-14), and the projected lookups
it needs (`kiln/crates/kiln_ast/src/ns_lookup_exact.rs`: `lookup`,
`lookup_operator_unqualified`, `adl_lookup`, `direct_namespace_lookup`).
The request extends that rule to a `DEPENDENT` entry with an unqualified
definition set, role `Expr` or `Operator`:

`dependent_site_admissible(session, site) -> Ok(lost) | Err(reason)`

Admissible when all hold under the session's projected move:

- the projected definition set is a subset of the recorded one (same
  declarations and same found keys);
- its shape is the same: functions and function templates only, or empty
  where the recorded one was empty;
- every recorded selection of the site's group with an Ordinary or Both
  route is still found; every ADL-route selection is still found by ADL from
  the projected associated namespaces; no recorded row's ADL set gains a
  declaration;
- for C++20 rewritten comparisons, rewrite-target suppression is unchanged;
- the WP-5243 basis holds.

Typed refusals: `Gained`, `GainedExisting` (an existing destination member),
`ShapeChanged`, `SelectedLost`, `AdlGained`, `RewriteTargetChanged`,
`TemplateIdBasis`, `NoEvidence`. `Ok(lost)` lists the lost candidates.

DONE cases, each with the admissible twin beside the refused one:

1. Hiding release, named call: the inner-namespace candidate stays, the
   holder moves, a global function of the name exists: `Gained`. Without the
   global function: `Ok`.
2. The same for an operator in an inner namespace.
3. The holder stays and its inner hider moves; an outer stayer becomes
   visible: `Gained`.
4. An existing member of the destination with the name: `GainedExisting`.
5. A variable, type or class template of the name becomes visible:
   `ShapeChanged`.
6. A block-scope using-directive in the holder whose nominee stays: the
   nominee's members now appear at the global namespace and are hidden or
   exposed accordingly.
7. A witnessed site whose selected candidate moves with the holder while
   unselected ones stay: `Ok(lost)`.
8. A selection with an ADL route: type and function move together: `Ok`. The
   function stays and the type moves: `SelectedLost`.
9. C++20 `a != b` selecting a rewritten `operator==` whose matching
   `operator!=` lands on the other side: `RewriteTargetChanged`.
10. The `read` fixture: C++17 `TemplateIdBasis`; C++20 with a global `read`
    `Gained`; C++20 without it `Ok`.
11. A site in a twin part (a trailing requires-clause on a non-first
    declaration): the answer is for the group.
12. Modules active, an unanswerable macro site, Incomplete coverage:
    `NoEvidence`.

**KR-B (new, small): ADL reach of a dependent call site.** A record on the
callee's pattern entry, made where `REF_DEPENDENT_CALL` is made
(`kiln/spec/ast.md` §18.12.8): `None` (no argument, or the name is not
called), `Fixed` (no type-dependent argument; ADL's namespaces are known at
the definition), `Dependent`. DONE cases: `declval<Iters>()` is `None`;
`read<T, A>(memory, endian)` at `Endian.h:70` is `Fixed`; the same call at
`Endian.h:79` is `Dependent`; `f(args...)` is `Dependent`; `&f<T>` is
`None`; a dependent operator is `Dependent`; carried in PCH and module
images.

**Separate defect class to raise with Kiln (not part of C-6):** the
`operator==`/`operator!=` pairing of DONE case 9 applies to every move, not
only to template sites. Ask whether a non-template C++20 use is already
refused by the WP-5174 check when the pair splits.

## 4. Expected yield

What is known:

- Control: 1089/2837 (38.4%). Prototype: 1746 planned (61.5%). The prototype
  released witnessed and unwitnessed sites alike and kept Incomplete ones.
  On SupportTests (3889 owned) the prototype plans 35.5% against 29.4%, with
  3 units clang cannot parse (the `read<>` class twice, the `yaml` leader
  once) and nothing verified.
- The fold counterfactual in HANDOFF, 2473/2837 (87.2%), tied "only where a
  selection is recorded". It released unwitnessed sites and assumed no
  Incomplete site.
- So neither number measures the revised rule. The gap from 61.5% to 87.2%
  is Incomplete sites and failed joins on this Kiln draft.

What follows from the structure of S6:

- Ties are pairs, and a stay spreads in both directions
  (`spec/migrate.md` §4.3). One site that keeps its whole candidate set ties
  that operator's entire family together. If the family holds one stay seed
  (the BitmaskEnum using-declarations written in a macro body are such
  seeds, `llvm/ADT/BitmaskEnum.h:83-92`, `:189`), the family stays, and so
  does every holder that selected a member of it.
- So yield is not proportional to the share of rows in the keep classes.
  A few keep-all sites on `==`, `<`, `|`, `&`, `*` or `<<` can restore most
  of the component.

My expectation, to be replaced by the measurement:

- With unwitnessed sites held (the default), most of the component stays on
  the slice. `lib/Support` instantiates a small part of the ADT headers, and
  member functions are instantiated lazily, so unwitnessed operator sites
  will be plentiful. I expect a result near control, not near 61%.
- With stage 2 on, the result is the prototype's 61.5% minus what K2, K4,
  K5, K6 and reinstated sites hold, on this Kiln draft. Reaching the high
  80s also needs the Incomplete gaps closed (WP-5165) and the verify gap on
  content-keyed units closed (V-2).
- Route B (removing the seeds: Slip -177, -198, Kiln WP-5240) and C-6 are
  complementary. With no stay seed in a family, kept ties cost nothing.

The measurement that tells, on the kept slice store, without Kiln changes
except where noted:

1. **Row census.** Each kind-35 row by class (K1 with its gap class from
   Kiln's `coverage_census`, K2 by reason, K3 Ordinary or Both, K4, K5, R-W,
   R-U) and by role (operator or named call), per observer and folded per
   (file, site). K6 needs KR-B; until then count "named call, no selection".
2. **Fold counterfactuals,** moved of 2837 for each:
   - V0 control;
   - V1 the revised rule, unwitnessed held;
   - V2 V1 plus unwitnessed operator sites released;
   - V3 V2 plus unwitnessed named calls released (the prototype's bound);
   - V4 V2 with K1 treated as releasable (what closing the Incomplete gaps
     would buy).
3. **Ablation.** For each keep class alone: V3 with only that class held.
   This names the class that re-forms the component.
4. **Seeds.** For the largest remaining component in V1 and V2: the stay
   seeds and the kept rows on the path to them (the replay used for route B).

Decision from it: if V1 is near control and V2 recovers most of the gain,
stage 2 goes to the operator with those two numbers. If one keep class
dominates the ablation, that class gets its fix first (K1: Kiln gaps; K2:
V-2; seeds: route B).

A later option for what stays held, not designed here: boundary forwarders
(direction D-2). A using-declaration in the new namespace after each
staying overload restores the old definition set and the old ADL set for a
moved holder, so a kept tie is satisfied without the holder staying.

## 5. Implementation order and permanent tests

No fix round on the prototype's current rule. Each step lands with its
tests; every finding class becomes a permanent, non-`zz` test.

**Step 0. Census and counterfactuals (no behaviour change).** The replay of
section 4 on the kept store. Run on the hub. Its numbers go to the operator
before step 2 is chosen.

**Step 1. Zero rows is not a certificate.** Kind 38 carries a class per
row; the fold applies section 3.3 with unwitnessed sites held; the spec text
"selects another candidate or no user candidate" is split into the two
cases. Tests:

- `wp425_zero_selections_can_change_cxx17_template_id_parsing`
  (`migrate_run.rs:3044`) flips: closed and open mode both compile in C++17
  and C++20, and `readNext` stays with `read`.
- The `declval` shape: a namespace-scope `using std::declval;`, an alias
  template with `decltype(*declval<Iters>())`, never used: no split. The
  same with `using Witness = ...<int *>;`: the selected shadow holds the
  tie.
- Two observers, one instantiating the template with a built-in selection,
  one not: the tie is released in both.
- Two observers, one selecting the candidate through an Ordinary route: the
  tie is kept.
- The existing unit test `wp425_complete_selection_keeps_only_the_selected_ordinary_candidate`
  (`holds.rs`) gains the unwitnessed case.

**Step 2. Static keep classes K2, K4.** K2 reads the digest's admission.
Tests: a `static_assert` with a dependent `<` in a class template (the
`PointerIntPairInfo` shape) keeps its ties and verifies; a set site in an
unevaluated operand of a generic lambda; a closed set `(f)(t)`; a shadow of
a function outside the migrated namespaces at a witnessed site that does not
select it.

**Step 2b. Written namespace leaders under a split (not C-6; -197 with
-191).** Tests: a file with `using namespace legacy; using namespace yaml;`
and an out-of-line `bool yaml::dump()` whose namespace `legacy::yaml` the
plan splits: the leader is respelled and clang accepts; the same with the
definition written in a macro: refused, no pair, clang accepts; a split
that leaves the moved counterpart empty: the stub decision follows
`split_nominee_emptiness`. C-6 depends on this step.

**Step 3. Verify reporting (V-1) and the judge channel.** Verify reports,
per refused relaxed pair, each set site with its pre and post element keys,
`scoped` classes, refusal reason and selected declarations. A refusal at a
released site reinstates it; so does a post-image parse failure in a holder
with a released site. Tests: a hiding-release fixture (inner candidate
stays, holder moves, global function gained) converges with the site
reinstated and `wrong` 0; the mirror with the holder staying.

**Step 4. After the pin move to Kiln with WP-5165 and WP-5243.** K5 rows
from the WP-5243 record; the `template_id_parse_admissible` check as the
fail-closed guard. Tests: the `read` fixture with a witness that selects one
template while the other stays (admissible, one template still visible);
C++17 and C++20 observers of one header in one run; a template-id that is
not called.

**Step 5. After KR-A and KR-B are on the pin.** The prediction channel and
K6. Tests: one Slip fixture per KR-A DONE case that reaches a plan
(1, 3, 4, 5, 9), each asserting the site is reinstated in the round it is
proposed; `Endian.h:70`'s shape (no type-dependent argument) keeps its ties
when unwitnessed.

**Step 6. Verify gap V-2.** Content-keyed units that hold an admitted set
site are paired by their relaxed digest under the effective closed-world
premise. Then K2 drops the content-keyed reason. Test: the
`PointerIntPairInfo` shape moves with built-in selections and verifies.

**Step 7. Optional, by measurement.** Stage 2 (`release-unwitnessed`,
operator sites, needs KR-A and the operator's word). Releasing the ordinary
tie of a Both selection where kind 7 holds the row with both routes.

**Landing bar for C-6:** step 2b landed first; judged slice and SupportTests
on the hub at a pin on Kiln main: `wrong` 0, clang rejections 0, verify refusals not above
control, moved % of owned reported for V1 and, if agreed, V2.

## 6. Notes on the prototype's code

- `Selections::ordinary_found` returns an empty set for a Complete group
  with no rows (`holds.rs:656-700`), and `required` is then false for every
  candidate (`holds.rs:833`). This is the defect of section 0.
- The `required` set is keyed (holder, found) per file
  (`holds.rs:724`, `:889`), so one site's selection keeps the pair for every
  site of that holder. That is conservative and can stay.
- `observe` fails the whole site closed when a row with an Unqualified or
  Both lookup has no selected ordinary route (`holds.rs:711-719`). Keep.
- Still-dependent substitution rows are skipped (`holds.rs:685`). A site
  with only such rows is unwitnessed under the revised rule.
- The fold applies the kind 38 fact per blob (`fold.rs:1297`, `:1785`). The
  witness of section 3.3 is a property of the site across observers, so the
  fold needs the classes of all blobs of a file before it decides.
