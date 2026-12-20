# Rule S condition 4: one pack predicate

Design for the pack guard of Rule S (`spec/verify.md` §4.5 condition 4; work-package documents
WP-291 and WP-473). Slip commits read: `98e9a819f` (the Rule S package, Kiln pin `147b63a1d`)
and `f3220c61a` (the stacked pack package, Kiln pin `a956d292a`). All paths are repo-relative;
Kiln paths are in the Kiln repository at `a956d292a` unless a pin is named.

## 1. Decision

The guard stops being a list of refused pack forms and becomes one allow-list predicate over the
tree that is holed: **Rule S accepts a specialisation only when no pack is declared in, and no
written name denotes a pack in, the bounds of its definition tree (`pack_free`)**. It is read
from two Kiln records (the declaration table and the written-reference table) with Kiln's own
two-fact pack test, and it names no declaration kind and no expression kind. Refusing the whole
definition is not required for soundness in the abstract; it is the only condition that needs
no per-form guarantee from Kiln, and three review rounds showed that per-form reasoning in Slip
does not converge. `PackHazards`, `packish`/`expands_pack`, the capture-ellipsis test, the
`ParamData::PACK` test and the `pack_query` refusal are deleted. No new Kiln record is needed.
The benchmark stays accepted. The stacked package's accepted forms are refused by default and
may return only as one explicit exemption with its own Kiln guarantee (§4).

## 2. The predicate

### 2.1 Definition

For a side whose instantiated definition tree `D` is holed (a `derived_changed` key; a direct
holder's written tree is not instantiated and takes no pack condition), let `H` be the file and
byte interval that `site_sides` already passes to the guard: the definition tree's root bounds
(`crates/slip_digest/src/tree/site.rs` at `98e9a819f`, the `hazards.check(f, lo, hi)` call).
The root bounds are the hull of the root's children: parameter list, mem-initializers, body
(`crates/slip_digest/src/tree/build.rs`, `build_definition_root`, `FinishDefRoot`).

```
is_pack(d)   = ast.template_parm(d).is_some_and(|p| p.pack)
            || the declared type of d is TypeView::PackExpansion
pack_free(H) = M1 && M2
  M1: no declaration d with is_pack(d) has its position inside H
  M2: no written-reference row whose range lies inside H has an entity e with is_pack(e)
```

`is_pack` is Kiln's own model, stated once in one Slip function (§3, rows 1 and 2). The
position of a declaration is its Kiln location (the `decl_extent` row when present, else
`loc()`); the range of a reference is its expansion location when it comes from a macro. A row
or declaration that is a pack and cannot be placed relative to `H` counts as inside. The
predicate is evaluated on both images; either failing refuses with the one reason `pack`. The
site-level checks of condition 4 that are not about packs stay: instantiation-dependence of the
site and of its ancestors up to the full-expression, and `generic_lambda` when the site lies in
the body of a generic lambda.

### 2.2 Why packs are dangerous

Rule S leans on four assumptions. Packs break each through a different mechanism:

| Assumption | What breaks it | Consequence if unguarded |
|---|---|---|
| A1. A rebuilt node keeps the pattern node's written extent, so the hole lands on the site's instance | Kiln's extent rule was unstated or defective for pack forms at the Rule S pin: `sizeof...` and pack-index results ended short, lambdas rebuilt under packs were not specified | a hole on the wrong node; a wrong acceptance needs a wrong extent equal to the site's, which cannot be excluded by argument |
| A2. One pattern node gives one instance node | an expansion or fold repeats its pattern k times with one extent; a lambda in an expansion pattern gives k closures; k = 0 removes the node | k holes or none; `locate` ties already answer `unaligned` |
| A3. A local is named by the place of its declaring name, and one place is one entity | a function parameter pack, a binding pack, an init-capture pack and a captured pack give k entities at one place | a reference that moves from one element to another is invisible; only a pack index can move it (`constexpr int i = <site>; ... ts...[i]`): equal holed digests, different program |
| A4. Nothing above the site depends on the instantiation | every pack form is instantiation-dependent in Kiln (§3 row 4) | already refused by the dependence test; the `packish` kind lists were redundant with it |

So the real, pack-specific soundness hazards are A1 (a Kiln contract question) and A3 (a naming
question). A2 and A4 are covered by rules that are not about packs. The round-3 review shapes
(`list<T...>` or `list<decltype(xs)...>` in a sibling lambda) are failures against the ruling
"no pack takes part", not demonstrated wrong acceptances: their instance trees are equal outside
the site. They show that a form list keyed on declaration kinds misses forms, which is the
defect this design removes.

### 2.3 Minimal sound condition, and why this one is chosen

The minimal sound condition is: naming outside the hole is injective, exactly one instance node
has the site's extent with nothing dependent at or above it, and Kiln's extent contract holds
for every node `locate` reads. The first and third need a per-form statement (which forms
select among elements, which forms Kiln specifies and tests). `pack_free` is stronger and needs
none: if no pack is declared or named in `H`, substitution into `H` performs no pack operation,
and the instance is, inside `H`, what a non-variadic template gives.

### 2.4 Fail-closed argument

Every pack operation names or declares a pack where it is written: an expansion's pattern and a
fold's operand contain an unexpanded pack, which is a name of a pack ([temp.variadic]);
`sizeof...(p)` and `p...[i]` name `p`; a pack capture names or declares a pack; a declaration
is multiplied only if it is a pack or lies in an expansion pattern, and that pattern names a
pack. A name that is not written does not exist for this purpose: an implicit capture exists
only because the body names the pack; an alias or a type declared outside `H` whose definition
expands a pack is not a pack and is expanded outside `H`. Hence `M1 && M2` implies that no node
or declaration inside `H` comes from expanding, folding, counting or indexing a pack, and none
is multiplied. A forgotten case can only be a pack that is neither declared nor named in `H`
and still acts in it, which contradicts the language rule or one of three Kiln facts:

- K1. the written-reference table has a row with the resolved entity for every written name
  that Kiln resolved, in a unit parsed without errors with `unrecorded()` empty (§3 row 5);
- K2. every pack entity satisfies `is_pack` (Kiln marks its own references to packs with the
  same two facts, §3 row 1);
- K3. every written declaration has a position.

These are residual assumptions on Kiln, not on Slip. A unit that fails K1's preconditions is
already not comparable.

### 2.5 The fallback and the record that would sharpen it

If K1 is ever shown false for pack names, the fallback needs no new record: replace M2 by "no
template parameter list in scope of the pattern declares a pack and no enclosing function has a
pack parameter" (declaration table only). Cost: every member of a variadic class template is
refused; the benchmark still passes. A sharper predicate (admit a definition whose pack use
does not reach the compared tree's hazards) would need one instance-side record, a set
`TemplateTables::pack_substituted` of the expressions and declarations made by pack
substitution, set at Kiln's substitution chokepoints (expansion, fold, `sizeof...`, pack index,
parameter expansion). It is not requested: the predicate above does not need it.

## 3. Kiln evidence

| # | Fact | Where |
|---|---|---|
| 1 | A reference to a declaration is marked `UNEXPANDED_PACK \| INSTANTIATION` when it is a non-type template parameter pack or its declared type is `TypeView::PackExpansion` | `crates/kiln_ast/src/builder.rs:1854-1865` |
| 2 | Kiln's pack test: a template parameter with `pack`, or a `ParmVar`, `Var` or `Binding` whose type is a pack expansion (function parameter, init-capture and structured binding packs) | `crates/kiln_sema/src/templ/actions.rs:2676-2686` (`is_pack_decl`, on `Sema`); binding pack type set at `crates/kiln_sema/src/struct_bind.rs:515-526`; init-capture pack type at `crates/kiln_sema/src/lambda/capture.rs:1686-1704` |
| 3 | The `UNEXPANDED_PACK` bit is consumed by the expansion: expansion, pack index and fold nodes are built with `.without(UNEXPANDED_PACK)`; only nodes strictly inside a pattern keep it. Types carry `TypeFlags::UNEXPANDED_PACK` but have no positions; statements have no dependence bits; `SizeOfPackExpr` holds a declaration, not a reference node | `crates/kiln_ast/src/templates.rs:3486-3570`; `crates/kiln_ast/src/expr.rs:392-413`, `3634-3662`; `crates/kiln_ast/src/types/kinds.rs:160` |
| 4 | Every pack form is instantiation-dependent: expansion and fold (`DEP_ALL`), pack index, `sizeof...` (`VALUE_INST`), `SubstNonTypeTemplateParmPackExpr`, `FunctionParmPackExpr` | `crates/kiln_ast/src/templates.rs:3486-3570`, `3700-3745` |
| 5 | Written references: one entry per written name; a definition-resolved name in a pattern carries its entity; "nothing is silently omitted" except declared names, tokens that never reach the parser and listed non-names | `spec/ast.md` §18 (`12349-12408`), §18.8.1 (`13965-14033`); row type at `crates/kiln_ast/src/written_refs.rs:1141-1168` |
| 6 | `LambdaData` records closure, call operator, captures (with `ellipsis`), body and brackets, and no pack fact; the lambda's "has packs" state is sema-time only and reaches the AST only as the `LambdaExpr` dependence bit for packs declared outside the lambda | `crates/kiln_ast/src/lambda.rs:48-118`; `crates/kiln_sema/src/lambda/mod.rs:261-269`, `1692`; `crates/kiln_ast/src/builder.rs:3742-3772` |
| 7 | Extent contract at the Rule S pin `147b63a1d`: rebuilt nodes, pack expansions, folds and lambdas without packs are stated; `sizeof...`, pack index and lambdas with packs are not | `spec/ast.md` §21.2 at `147b63a1d` (`26779`, `26784`, `26799`) |
| 8 | Extent contract at `a956d292a`: adds `sizeof...` and pack index (results keep the pattern extent, in a lambda body as anywhere; origin maps `size_of_pack_origin`, `pack_index_origin`, `pack_index_written`) and lambdas with packs (one closure per element in an expansion; a pack expansion in a body is expanded in the one rebuilt closure; a generic lambda's own pack stays unexpanded) | `spec/ast.md` §21.2 (`26794-26829`, `26877-26912`); `crates/kiln_ast/src/templates.rs:413-431`; tests in `crates/kiln_parse/tests/expr_extents.rs`: `structured_binding_pack_extents_survive_instantiation` (2537), `instantiated_pack_lambda_bodies_keep_pattern_written_extents` (3496), `instantiated_sizeof_and_pack_index_keep_pattern_written_extents` (4092) |

Rows 3 and 6 are why flags or `LambdaData` alone cannot carry the predicate: a type-only use
(`list<T...> l;`), `sizeof...(ts)` and anything at statement level show no flag on any
positioned node. Rows 1, 2 and 5 are why the declaration and reference tables can: every such
use writes the pack's name. The round-3 guard used `ParamData::PACK` instead of row 2, which is
why binding packs passed it.

## 4. Fit with the stacked package, and cost

**The benchmark.** `llvm/include/llvm/Support/Parallel.h`, `parallelForEachError<R, Func>`
(LLVM 19, about line 285): no pack is declared or named in its parameter list or body. The site
lambda has two ordinary parameters; its sibling `[&Fn](auto &&V)` is generic without a pack.
`pack_free` holds; it stays accepted.

**The Rule S package (`98e9a819f`).** Flips:

- `wp291_control_pack_free_generic_sibling` becomes refused `pack`: its pattern declares the
  parameter pack `ts` and names `T` in the parameter list, which is inside the root bounds.
  Replace it with the two controls of §5.2 (pack only in the template head; pack only in the
  enclosing class template).
- Untested today, accepted today, refused after: a definition with an expansion or fold
  outside every lambda and away from the site (the corpus has one such template around a
  `joinErrors` call, `SimpleRemoteEPC::Create` in
  `llvm/include/llvm/ExecutionEngine/Orc/SimpleRemoteEPC.h`), and any function with its own
  parameter pack.
- Reason-only changes: pack shapes that answered `generic_lambda` or `pack_query` answer `pack`.

**The stacked package (`f3220c61a`).** Its accepted forms do not remain acceptable under the
predicate; they are refused unless admitted by the one exemption below. Its default-capture
rule is deleted, not kept: an implicit capture is no written name, an explicit pack capture is
a written name or a declaration of a pack, so the predicate decides both without reading
captures.

*Exemption E (optional scope of the stacked package, Kiln pin `a956d292a` only).* A
written-reference row inside `H` is not counted by M2 when its entity is a **template
parameter pack declared outside `H`** and the row is the pack operand of a pattern
`SizeOfPackExpr` or `PackIndexingExpr` node. Guarantee: §3 row 8 for the extent and the
instantiated form; no element of a template parameter pack is a local named by place (the
result is a literal, a type, or a substituted value), so A3 does not arise. Nothing is exempt
from M1. This is accept-polarity: a form that E forgets is refused.

Tests of the stacked package that flip to refused `pack` (every pattern that declares a
function parameter pack, a binding pack or a lambda's own pack in `H`, or folds):
`wp473_sizeof_pack_beside_the_lambda`, `wp473_pack_index_in_a_sibling_lambda`,
`wp473_pack_query_in_the_same_lambda`, `wp473_index_in_the_same_lambda`,
`wp473_param_index_same_statement`, `wp473_param_index_other_statement`,
`wp473_captured_parameter_index`, `wp473_structured_binding_index`,
`wp473_generic_lambda_own_index`, `wp473_sibling_fold`,
`wp473_pack_index_kept_until_the_sibling_lambda_is_instantiated`, the accepted halves of
`wp473_lambda_pack_operand_and_fold_twins`,
`wp473_ordinary_and_pack_bindings_share_one_decomposition`,
`wp473_lambda_and_pack_require_exact_instance_extent`, and the accepted controls of
`wp473_the_selected_element_matters_even_with_an_unchanged_index_expression` (its twins stay
refused, now as `pack`), and `wp473_type_index` (a type pack index `T...[0]` is a type: it has
no positioned node, so E cannot admit it). Tests that stay accepted under E only if their
pattern has no function parameter pack: `wp473_nttp_pack_index_beside_the_lambda`,
`wp473_nttp_index`, `wp473_sizeof_other_pack`; rewrite them over template-head packs.

The stacked package's digest change (Kiln's identity through `local::key_outer` for binding
references and for a selected parameter, `crates/slip_digest/src/tree/build.rs` at `f3220c61a`,
about lines 1236 and 3300) served the index into a local pack. With local packs refused it has
no consumer: drop it from the package. If a later exemption admits an index into a local pack,
it returns in general form: every element a pack index selects (the nodes of
`TemplateTables::pack_index_written`) carries Kiln's identity, with no test of the declaration
kind at the call site, and where Kiln has none (`KEY_LOCAL_REF`, `KEY_LOCAL_SHARED`) the stream
is indeterminate. The kind tests at those two lines would leave an element of an init-capture
pack named by place only.

Value judgement: pack indexing is C++26 and a body that counts a pack without expanding it is
rare, so E is worth landing only when the corpus's `verify.sites.refused.pack` list shows such
bodies. Function-parameter packs return only through further exemptions, each with a stated
Kiln guarantee, a Kiln test and a killing mutant; none is proposed here.

## 5. Test matrix

All in `crates/slip_cli/tests/transform_map.rs`, permanent, each as a template with a declared
site `foo(a, b)` in a lambda-free statement or in a plain site lambda, instantiated once. Every
signature shape has one ordinary parameter written before the pack use, so `H` spans it.

### 5.1 Refused, reason `pack`

1. The round-3 probes, landed as permanent tests (file `crates/slip_cli/tests/zz_review_291_r3.rs`
   on branch `probes/review-291r3`): sibling lambda type-expands a binding pack; site lambda
   type-expands a binding pack; `list<T...> l;` in the site lambda; class-template member with
   `list<T...>` in a sibling lambda; `ilist<N...>`; `list<decltype(ts)...>` in a `[&]` lambda.
2. Every refused pack test of the Rule S package (`wp291_w5_*`, `wp291_d1_*`, `wp291_d2_*`,
   `wp291_site_lambda_*`, `wp291_sibling_lambda_*`, `wp291_lambda_*`), reasons re-pinned.
3. Folds: unary, binary, and a fold in a statement with no lambda in the definition.
4. Captures: `[ts...]`, `[&ts...]`, `[...xs = ts]`, `[&...xs = ts]`, and `[=]`/`[&]` whose body
   names the pack.
5. A lambda inside an expansion pattern (`g([&] { return ts; }()...)`), site elsewhere.
6. A generic lambda's own pack: named and used, named and unused (`[](auto... v) { return 0; }`),
   unnamed (`[](auto...) { return 0; }`, `[]<class...>() { return 0; }`).
7. Signature of the pattern, inside `H`: pack in a default argument, in `noexcept(...)`, in a
   trailing return type, in a trailing requires-clause; an own function parameter pack with a
   pack-free body.
8. Binding packs in a non-variadic template: used in an expression (`f(xs...)`), used only in a
   type (`list<decltype(xs)...>`), declared and unused.
9. Nested lambdas: the pack named only in the innermost; only in the outermost capture list.
10. `sizeof...(ts)`, `sizeof...(T)`, `ts...[0]`, `T...[0]`, `N...[0]` in the Rule S package
    (all), and in the stacked package those that E does not admit (operand declared in `H`;
    the type index `T...[0]`).
11. A statement that only names the pack: `(void)sizeof...(T);` beside the site.
12. A pack named through a macro argument and through a macro body.

### 5.2 Accepted controls

1. The benchmark shape and `wp291_parallel_move_only_arguments_in_the_reduction_lambda`.
2. Pack only in the template head: `template <class... T> int each(int a) { ... }`.
3. Pack only in a requires-clause on the template head.
4. Pack only in the enclosing class template, member body pack-free.
5. Pack in an unrelated sibling member function of the same class template.
6. A non-pack generic sibling lambda; `wp291_variant_nested_lambdas`.
7. An alias declared outside `H` whose definition expands a pack, used inside `H` by its name.
8. Stacked package only, under E: `sizeof...(T)` and `N...[0]` of a template-head pack, beside
   the lambda, in a sibling lambda and in the site lambda; each with a twin whose pre- and
   post-images differ outside the site, refused `holed_differs`.

### 5.3 Hand mutants of the call site

| Mutant | Killed by |
|---|---|
| drop M1 | 5.1 row 6 "named and unused", row 8 "declared and unused" |
| drop M2 | 5.1 row 1 `list<T...>` in a class-template member, row 11 |
| `is_pack` without the template-parameter fact | 5.1 row 1 class-template member |
| `is_pack` without the pack-expansion-type fact, or with `ParamData::PACK` in its place | 5.1 row 8 "used only in a type" |
| `H` narrowed to the innermost lambda body holding the site | 5.1 row 1 sibling shapes, row 11 |
| `H` narrowed to the body (parameter list left out) | 5.1 row 7 default argument |
| `H` widened to the whole declaration (template head included) | 5.2 rows 2 and 3 |
| `H` widened to the enclosing class or the file | 5.2 rows 4 and 5 |
| E admits a pack declared inside `H` | 5.1 row 10 `sizeof...(ts)` under the stacked package |
| E admits any reference to an outside pack | 5.1 row 1 `list<T...>` under the stacked package |

Evaluating the predicate on the post-image only repeats what the site's dependence test says
(a pack name added inside the site makes the site dependent; added outside it, the holed
digests differ). That mutant is equivalent; do not add an arm to kill it.

## 6. Stop rule

The design is unsound or insufficient, and the next step is not another change in Slip, when a
review shows any of:

1. **A pack acts in a definition for which `pack_free` is true as defined.** A probe expecting
   `pack` is accepted, or a wrong acceptance involves a pack, while no pack is declared or
   named in `H`. Then K1, K2 or K3 is false. The finding goes to Kiln with the reproduction
   (missing reference row, missing position, pack entity outside the model); until Kiln
   answers, Rule S uses the fallback of §2.5. No kind test is added to Slip.
2. **A proposed fix names a declaration kind, an expression kind, or a capture form in the
   guard.** That is the shape this design replaces; stop and return to this document.
3. **A wrong acceptance involves a reference E admits.** E is withdrawn whole, and returns only
   with a Kiln statement and test for the case found.
4. **A mutant of §5.3 survives**, other than the equivalent one. An arm without a killer is a
   test-matrix defect or dead code; it is resolved before landing, not accepted.
5. **A wrong acceptance in a pack-free definition.** It is not a pack question; it belongs to
   conditions 1 to 3 or 5, and must not be answered by widening this predicate.
6. **Cost.** If the benchmark flips, the implementation is wrong, not the design. If the
   corpus's `pack` refusals grow past the few templates named in §4, the answer is a further
   exemption with a Kiln guarantee, decided from the list of refused templates, never a
   narrower `H`.
