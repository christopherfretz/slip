# Rule S condition 4 revisit: the pack guard by ownership

Design revisit of 2026-12-20 for Slip PR #324 (head `3fe6183236d6`) after five review rounds.
It replaces §2.1 and §2.5 of `probes/rule-s/design.md` (branch `probes/rule-s-design`); its
hazards (§2.2), `is_pack` and the site-level checks stay. Kiln is read at the pin `a956d292a`;
Kiln main `58c54d72f` adds two commits that change no code, so every Kiln `file:line` holds on
both. Claims marked *probed* were run through `slip_kiln` at that pin with the prototype in
`probe/` beside this file (§10).

## 1. Decision

Condition 4 stops asking **where** a pack is written and asks **which declaration holds it**.
Kiln stores the holder of every written name (`WrittenRef::enclosing`, "stored, not derived
from ranges"), so an included fragment, an included body tail and a macro need no handling: the
round 4 and round 5 repros are refused with no file, offset or inclusion range read (*probed*).
The hull `H`, the include-chain walk and the endpoint guard are deleted; no extent is derived in
Slip. No Kiln change is needed to land. One Kiln record is requested (§8, R1): the declaration
side of the same question is answered today by composing three Kiln records, and one rare shape
cannot be placed with them; that shape refuses. Candidate **A** is chosen, **B** as a
declaration-holder record is the sharpening, **C** is rejected (§5).

## 2. The predicate

```
is_pack(d)   unchanged: template_parm(d).pack, or the declared type of d is a PackExpansion
owners(d)  = { refs.text_owner(d) if it is not d } ∪ { ast.closure_owner(d) }
           ∪ { ast.decls.lexical_ctx(d) }
heads(d)   = the template parameter lists Kiln attaches to d:
             template_info(described_template(d)).params and partial_spec_info(d).params
declares_pack(list) = some parameter p of the list has template_parm(p).pack, or
             template_parm(p).params (a template template parameter's own list) declares_pack

PackHolders::of(ast), once per image: the upward closure, over owners, of three seed sets
  S-row   every written-reference row r whose entity x has is_pack(x): seed r.enclosing
  S-decl  every declaration d with is_pack(d) that is not a template parameter: seed d
  S-head  every declaration d with a list in heads(d) that declares_pack: seed each of
          owners(d); d itself is not seeded
  visiting x: insert ast.first(x); then visit each of owners(x)
  unplaced (one flag for the image) is set when a seeded row has enclosing == None, when a
  visited declaration is a template parameter, or when a visited declaration other than the
  translation unit has no owner

pack_free(e) = !unplaced && !holders.contains(ast.first(pattern_origin(e)))
```

It is evaluated on each image for the specialisation `e` whose definition is holed, where
`PackPositions::pack_free` is called today; either image failing refuses with the one reason
`pack`. `pattern_origin` is the existing function (`crates/slip_digest/src/tree/extents.rs:1110`
at the PR head). The predicate reads no `Loc`, `FileId`, offset, extent or inclusion record and
names no declaration or expression kind. `unplaced` refuses every key of the image; a new
counter `verify.sites.pack_unplaced` makes its cost visible.

Two asymmetries are deliberate: a pack **declared** in the root's own template head does not
make the root a holder (as at the PR head; S-head seeds the owners, not `d`), and a pack
**named** there does (Kiln gives a head's names to the templated declaration; cost in §6).
Minimality was checked by ablation (*probed*, §7.3): each seed set, each owner edge, the
nested-list step and `first` has a row only it refuses. `ctx()` beside `lexical_ctx`, `e` itself
as a root, a seed from a template parameter's context and `holders(id)` changed no verdict on
any case and are left out: an edge no row kills is the round 5 F12 defect class.

## 3. Kiln records read (pin `a956d292a`)

| Record | Where | Kiln's statement |
|---|---|---|
| `WrittenRef::entity`, `::enclosing` | `crates/kiln_ast/src/written_refs.rs:1146`, `:1150`; `spec/ast.md:12638` (§18.3), table `12652-12662`, `12667` | the innermost declaration whose text contains the name; a template head's names are held by the templated declaration, a lambda's head by its call operator; a template parameter holds nothing |
| Kiln's check of it | `crates/kiln_sema/src/written_refs/declarative_verify.rs:114-121` | `check_enclosing_extents`: the holder lexically contains the row |
| `WrittenRefs::text_owner` | `written_refs.rs:4614`, `:4572`; `spec/ast.md:12763` (§18.3.2) | the declaration that owns a function-prototype parameter's text |
| `Ast::closure_owner` | `crates/kiln_ast/src/lambda.rs:257`; `spec/ast.md:10539-10556` (§5.9) | the innermost declaration whose text holds the lambda-expression; the **template parameter** for a lambda in its default argument or type |
| `Decls::lexical_ctx` | `crates/kiln_ast/src/decl.rs:2756` | the lexical context (`ctx` unless `HAS_LEXICAL_CTX`) |
| `Ast::first` | `crates/kiln_ast/src/ast.rs:1800` | first declaration of a redeclaration chain |
| heads | `crates/kiln_ast/src/templates.rs:1674`, `:1280`, `:62`, `:1664`, `:276`, `:71-85`, `:702`, `:48` | `described_template`, `TemplateInfo::params`, `PartialSpecInfo::params`, `TemplateParmInfo::pack` and `::params`, `param_list` |
| pack facts | `crates/kiln_ast/src/builder.rs:1854-1865`; `crates/kiln_sema/src/templ/actions.rs:2676-2686` | as in the previous design, §3 rows 1-2 |

## 4. Fail-closed argument

Let `T(P)` be the text of the pattern `P` and of every declaration written inside it, without
`P`'s own template parameter declarations. By the previous design's §2.4 (kept), every pack
operation performed when substituting into `T(P)` is written there as a name of a pack or as
the declaration of a pack.

- A name: K1 gives a row with its entity, K2 makes the entity `is_pack`, K3 gives `enclosing`,
  a declaration whose text contains the name, so `P` or a declaration inside `P`; K4 walks from
  it to `P`. The row lies on whichever redeclaration was written; `first` joins them.
- A declaration that is not a template parameter: K4 walks from it to `P`.
- A template parameter pack: its list belongs to a declaration `d` (K5); unless it is `P`'s own
  head, `d` is written inside `P`, and K4 walks from `owners(d)` to `P`.
- A step for which Kiln has no record sets `unplaced`: no holder, a walk that arrives at a
  template parameter (no Kiln record leads from a template parameter to its template), a walk
  that ends below the translation unit.

Over-approximation only refuses. Residual assumptions, all on Kiln:

- **K1, K2** as before (a row with its entity for every resolved written name; `is_pack`
  identifies every pack). **K3**, replacing "every declaration has a position": `enclosing` is
  the §18.3 holder; Kiln stores and checks it; `None` refuses.
- **K4**: if the text of a function or class `P` contains a declaration `x` that is not a
  template parameter, `P` is reachable from `x` over `owners`. *Probed* for about 90 shapes
  (§7.3). The one gap found, a lambda written in a template head, arrives at a template
  parameter and refuses.
- **K5**: a template parameter list written inside `P`'s text is attached to a declaration by
  `described_template` or `partial_spec_info`, or to a template template parameter. *Probed*:
  in a libc++ 19 unit, the 24 pack parameters of 1132 that no such list reaches are those of 4
  concepts and 20 out-of-line member definitions, which cannot be written inside a function or
  class.

K4 and K5 are compositions done in Slip; R1 turns them into one stored, checked Kiln record.

## 5. Candidates

| | What it is | Refuses, against the chosen design | Verdict |
|---|---|---|---|
| A | §2: holders from Kiln's owner records | (the reference) | **chosen**; sound today |
| B1 | Kiln `decl_holder(d)` for every written declaration, template parameters included | less: the unplaced shape is placed | **requested** (R1); `owners` becomes one edge, K4 and K5 go |
| B2 | Kiln per-definition bit "text declares or names a pack", set where rows are claimed (`written_refs.rs:7346`, `:7361`) | the same | not asked: it answers this one question; a holder record serves every "what does an edit of this declaration change" client |
| B3 | instance-side `pack_substituted` | less | rejected: one chokepoint per pack form is the per-form guarantee rounds 1-3 failed on, and a nested generic lambda's own pack is not substituted with `P`, so the declaration walk stays |
| C | §2.5 fallback: no template parameter list in scope declares a pack, no enclosing function has a pack parameter | every variadic function template and every member of a variadic class template: `head`, `box`, `sibling`, `alias`, `fragment`, both mandated controls | rejected. It also does **not** see a pack declared in the body (`[](auto... v)`, a C++26 binding pack: the round 4 and 5 declaration repros); it needs S-decl and S-head with the same walk, so it removes no placement |
| D | keep positions; ask Kiln for a definition extent that spans inclusions | as today | rejected: the stored holder is that fact per row, with no range arithmetic in Slip |

## 6. What changes for acceptance

Every site the PR-head predicate refuses stays refused: a record positioned in `H` is written
inside the definition, so its walk reaches `P`. Newly refused (all *probed*; the names are
programs in `probe/cases/controls`, `class`, `mut`, `w1`):

| Shape | Today | Now | Why |
|---|---|---|---|
| pack **named** in `P`'s own template head: requires-clause (`constrained`), default template argument (`defarg_names`), a parameter's type | accepted | refused | a head's names are held by `P` |
| pack named in the leading return type or decl-specifiers (`leading`) | accepted | refused | held by `P` |
| out-of-line member of a variadic class template (`ool`; in libc++ `function<_Rp(_ArgTypes...)>::swap`), also with two parameter lists | accepted | refused | the qualifier's `T...` is held by the definition |
| pack named only in an earlier declaration's default argument (`fwd`) | accepted | refused | redeclarations are one holder; today's answer depends on which declaration carries it |
| any key of an image holding a pack inside a lambda written in a template head (`w1_own_head_default`, `w1_head_in_head`) | accepted unless in `H` | refused, whole image | unplaced; 0 occurrences in the libc++ unit |

Kept accepted (*probed*): the benchmark shape (`generic`); pack only in the template head
(`head`); pack only in the enclosing class template, member defined in class (`box`,
`sibling::each` beside `other(T... ts)`, `alias::each`, a member of a variadic partial
specialisation); a non-pack fragment in a variadic template (`fragment`); `member`; a plain
member beside a variadic member template (`mt::each`), beside a friend template, beside a
default member initializer holding `[](auto...)`. `constrained` and `leading` become refused
rows. Not measured: how many slice sites the first four rows cost; a slice run at the
new head against the PR head gives it as the `pack` refusal delta. If material, R2 regains three.

Scale (*probed*): one unit including libc++ 19's `tuple`, `functional`, `variant`, `vector`,
`string`, `memory`, `algorithm`, `ranges`, `optional`, `map` at `-std=c++20`, 0 errors: 1633
pack-naming rows, none without a holder; 438 pack declarations, 914 heads declaring a pack;
`unplaced` not set; of 3188 specialised function and class definitions 2805 pass `pack_free`,
383 fail. The pass is linear in declarations plus rows; parse and predicate took 3.9 s.

## 7. Implementation and tests

**7.1 Deleted and added.** Deleted in `crates/slip_digest/src/tree/site.rs`: `PackPositions`
with `collect` (`:254-290`, including the endpoint guard at `:279`, which ends F12 by removal),
`include_points` (`:293`), the positional `pack_free` (`:317`), the `collect` call (`:385`), the
hull `children_bounds_of(&definition.root.children)` as the guard's input (`:427-437`), the
position unit tests (`:603-612`), and every use of `expansion_loc`, `include_loc`,
`loc_in_range_of` and `offset_of` for packs. Added: `PackHolders` (about 60 lines) and its call.
`is_pack` (`:242`), `PlaceRefusal::Pack` and the site-level checks are unchanged. In
`spec/verify.md` §4.5 (`2981-3016` at the PR head) the paragraphs on `H`, M1 and M2 by position,
inclusion ranges and "cannot be placed" are replaced by §2 in prose, the `unplaced` rule, K1-K5
as the trusted base and the table of §6.

**7.2 Test surface and CPU cost (F11).** `PackHolders` is a pure function of one image's AST and
a verdict is per function, so the form matrix becomes unit tests in `slip_digest` on
`slip_kiln::snippet::parse_with_tables`: one snippet per language level holds all refused rows
as separate templates with one caller, one holds all accepted controls, each row asserted by
name; each `unplaced` row gets its own snippet with a plain template that must also refuse.
About six parses replace two parses and two derived-unit builds per row in
`crates/slip_cli/tests/verify_sites/pack_routes.rs` (61 tests) and `packs.rs` (21).
`verify_sites` keeps what tests the route: pack on one image only (each side), the F10 tail
repro in both forms, a refusal that would otherwise be `unaligned`. `transform_map` keeps two
launched runs for packs: the accepted controls and one refused site. First step: run the
existing 82 tests unchanged against the new predicate; every refusal must hold. Target: both
binaries within 1.2x of main's CPU.

**7.3 Matrix.** Refused, by the seed that catches them (`*`: only that seed, edge or step
refuses it, found by ablation):

- **S-row**: round 5 F10 name form `f10a`*; round 4 fragment, three inclusions and a macro
  `r4a`*; `fwd`*; `group`; `constrained`, `leading`, `ool`, `defarg_names`; every round 1-3 form
  row; `forms` and `exotic2` (mem-initializer, default argument, trailing return type,
  `noexcept`, requires-clauses, captures, local and nested local classes, block-scope
  declarations, requires-expression parameter, handler, enumerator, `static_assert`, `alignas`,
  pack index, macro argument and body); `proto` p01-p12 (function-prototype parameters)*, which
  only `text_owner` refuses; `defarg_name`*, which only `closure_owner` refuses.
- **S-decl**: `bind_unused` (C++26 binding pack never named)*; `abbreviated`*; the generic call
  operator's own key in the round 5 F10 declaration form `f10b` and in round 4 `r4b`*.
- **S-head**: `defarg_head_unused` (`[]<class... X>()` in a default argument that is never
  instantiated)*; `unnamed_lambda_head`*; `w1_defarg_constrained`; `w1_trailing`; the enclosing
  function in `f10b` and `r4b`; `defarg_ttp_unused` and `w1_ttp`
  (`[]<template <class...> class TT>()`)*, which only the nested-list step refuses.
- **unplaced**: `w1_own_head_default`, `w1_head_in_head`; a synthetic row with `enclosing ==
  None` (a unit test on the walk: Kiln produces none from a parse).

Accepted controls: the list of §6, `clean_with_local` and its local class member, `k4_clean`,
`uses_builtin`.

Hand mutants, each with the row that must fail: drop S-row (`f10a`); drop S-decl
(`bind_unused`); drop S-head (`defarg_head_unused`); seed `d` itself in S-head (`head` is
refused); drop the nested-list step (`defarg_ttp_unused`); drop `text_owner` (`proto` p01); drop
`closure_owner` (`defarg_name`); drop `lexical_ctx` (every control is refused: walks end below
the unit); compare without `first` (`fwd`); use `e` in place of `pattern_origin(e)` (`f10a`);
ignore `unplaced` (the plain template beside `w1_own_head_default` is accepted); ignore
`enclosing == None` (the synthetic row).

## 8. Requests to Kiln

**R1 (a design part; does not block the landing): a holder for declarations.** A client can ask
which declaration holds a written name (`WrittenRef::enclosing`, §18.3) but not which holds a
written declaration. Slip composes it from `text_owner`, `closure_owner` and the lexical
context, and that fails for template parameters: a template parameter's context is its
template's context, and no record leads from the parameter to its template.

```cpp
template <class U> int a(U u, int d = []<class... X>() { return 0; }()) { return d; }
template <class U, int N = [](auto... w) { return 0; }(1)> int b(U u) { return N; }
```

In `a`, the pattern-side `X` has `ctx` = the namespace: nothing on `X` says it is written inside
`a`. In `b`, `closure_owner` of the closure is `N` (§5.9) and `ctx(N)` is the namespace: the
walk from `w` cannot reach `b`. Ask: `Ast::decl_holder(d) -> Option<DeclId>`, the innermost
declaration whose text contains `d`'s declaration, stored where holders are claimed and checked
like `check_enclosing_extents`: a template parameter gives the templated declaration (or the
template template parameter whose list declares it), a closure its `closure_owner`, a prototype
parameter its `prototype_param_owner`; `None` only for the unit and implicit declarations. It
is a general fact: Slip's relocation composes the same thing by hand
(`crates/slip_refactor/src/relocate/mod.rs` in Slip PR #350: `parameter_carrier`,
`template_params`, the `closure_owner` loop of `block_scope_ties`). With it `owners(d)` is
`decl_holder(d)`, S-head seeds from the parameter, and K4, K5 and the template-parameter
`unplaced` case go.

**R2 (only if the slice shows the cost).** A mark on a row for the part of its holder it is
written in: template head, decl-specifiers and declarator-id, or the rest. It regains
`constrained`, `leading` and out-of-line members of variadic class templates, under the PR-head
argument that nothing before the parameter list is holed. **Side finding, not investigated:**
in a function template body, `struct L { friend int fr(list<T...> *); };` (a declaration, no
body) is diagnosed "cannot define friend function in a local class definition".

## 9. Stop rule

This is the last Slip-side shape of the pack guard. After its implementation:

1. An accepted site whose text declares or names a pack, caused by a Kiln record (no holder, an
   owner edge that skips a holder, a pack failing `is_pack`): a Kiln defect, filed the same hour
   with the program. Slip adds the program as a test and nothing else.
2. The same caused by Slip's code differing from §2: one fix round, with its mutant.
3. A second class 1 finding in the declaration walk (K4, K5) before R1 lands, or any finding
   that needs a new rule in §2: stop. Rule S acceptance waits behind R1 and its pin move, and
   the project owner is given the moved-% cost of waiting. No further predicate patch in Slip.

## 10. Evidence and limits

`probe/src/main.rs` is the prototype (`rules_probe <std> <case dir> [include dirs]`; the rule
of §2 is `PROBE_ABLATE=ctx,origin_only`, further values are the mutants), built against Slip
`6b5afd0db`, whose Kiln pin is also `a956d292a`. Its 17 case directories are in `probe/cases/`.

Not verified: the slice cost of §6; libstdc++ (only libc++ 19 was run); Kiln main beyond its
diff summary; whether class specialisations reach condition 4 (the predicate does not depend
on it); the PR's 82 existing tests against the new predicate (argued in §6; first step of §7.2).
