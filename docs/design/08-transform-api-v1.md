# 08 — The transform API, version 1: structure, fragments, facts

Status: **design, revision 5 (2026-11-28)**, after four independent
reviews (§19 to §22 have the designer's notes on them). Not a
specification. **§6's rules are superseded by design
[09](09-namespace-migration.md)** (the banner there), and §16's
packages carry the prefix `API-` beside 09's `M4-`. It is the design
that [01](01-transform-api.md) §6 and [07](07-reference-transforms.md)
asked for: everything between version 0 of `<slip/meta.h>`
(`spec/api.md`) and a transform that manipulates no code as strings.
Nothing here is built. The spec text comes package by package from the
plan of §16; until a package lands, `spec/api.md` is the contract and
this document is a proposal.

The code of §10 was checked for syntax, with `clang++ -std=c++2c
-fsyntax-only`, against a header of declarations that has every name
this document introduces. That says the reference transforms are
well-formed C++ against these signatures. It says nothing of the host.

**The reference transforms are a floor, not the target** (the operator,
2026-11-28: "the real power of this part of the project would come from
its ability to describe transforms I can't even imagine"). So the design
is judged on three things: that the transforms of 07 are written with no
string operation on code (§10: the count is zero); that the core is
small and each primitive is there because it *cannot* be written over
the others (§2, and a "why primitive" line per function); and that
transforms nobody asked for compose from it (§11) or name an exact gap
(§17). Review 1 added a fourth, which outranks the rest: **no path
ends in a wrong verdict** (§9).

## 1. The decisions

| # | Decision | Where |
|---|---|---|
| D1 | **One written tree, not a query per construct.** Every written node (declaration, statement, expression, clause, reference) has a `syntax`, a parent, and named `part`s. `is_if`, `condition_of` and their kind are L2. | §3 |
| D2 | **Seven edit verbs on nodes**: `replace`, `remove`, `insert`, `reorder`, `requalify`, `reopen` and `insert_using_directive`, and two stances, `keep` and `refuse`. Unwrap and wrap are not verbs: they are `replace` with a copy, and the host's checks follow the *category* of what lands, not the name of a function. | §4 |
| D3 | **List edits are lowered in reduce**, not in map: a list operation is a claim on (list, element) that carries the observer's whole view of the list, so that two observers, two transforms or two guards removing neighbours give one correct byte edit, and two observers that see different lists are refused. | §4.5 |
| D4 | **A failed precondition is `errc::refused` with an open `refusal` reason**, thrown at the call, with no effect. L2 catches it to fall back or to block a group; uncaught, it fails the run. Bulk forms record a `refuse` stance and a report instead of throwing. | §4.2 |
| D5 | **A fragment is a string-literal template argument with typed holes and no name of its own.** Every name in new code is a hole, filled by `spell` (an entity), `declare` (an entity the run creates) or `identifier` (a name being declared). Nothing in a fragment's text is ever looked up; the parse at load is the authority for that. | §5 |
| D6 | **What "does not compile" honestly covers**: hole count and kinds, balanced brackets and the no-free-identifier rule when the transform is compiled; the grammar when the transform is loaded, before any subject is parsed; meaning only at the destination, by the post-image parse and obligations. | §5.4 |
| D7 | **Requalification is `spell` at a reference, made exact under the run's declared relocations**, with variants chosen in reduce by guards. `requalify(refs)` is its bulk form. The rule set is fixed and conservative; verification proves it. | §6 |
| D8 | **Values are host-side** (`class value`); `constant_value_of(e, assumptions)` folds, with run-time semantics, under **site assumptions** (this expression has this value). The residual expression is **L2**, built from the fold, `children_of` and `replace` with copies; each edit that drops code states its **typed justification** as an effect (`.because`). | §7, §9.3 |
| D9 | **`access_of` is one step and closed-world**: anything not recognised is `other`, which a transform must treat as an escape. | §7.4 |
| D10 | **Facts are named, keyed by entity key, folded by a host monoid; `holds` of a fact nobody contributed to is false.** A contribution may itself be a guard, which makes boolean facts a stratified fixed point solved in reduce with one parse. | §8 |
| D11 | **Same edit from several observers: the guards OR. A transform that needs AND says so with a fact.** That is version 0's rule (an observer that does not claim does not vote) carried to guards. | §8.4 |
| D12 | **Groups are named by an entity** (`group_of(e, tag)`), so they span translation units; a guard on any member is a guard on the group. | §8.5 |
| D13 | **A `reduce` entry and rounds exist, and are the last resort**: guarded alternatives first, guard-valued contributions second, a round only when *what to edit* is discovered in another unit. Rounds re-run map on the unchanged pre-image; only the last round's edits count. | §8.6 |
| D14 | **Verification: both answers of 07 §5, staged.** Stage 1: an exemption is an **edit site and nothing more**; everything outside the sites is aligned through the edit set and must be digest-equal, and `requalify`, `spell` and `identifier` edits get no exemption at all; what goes *into* a site is accounted copy by copy (source, multiplicity, order). Stage 2: each drop carries a typed claim that the trusted base derives again from the pre-image; **root assumptions** are reviewed, **derived** ones are proved or listed as unproved. A normalising walk of the pre-image is rejected. | §9 |
| D15 | **A layout change is one line per class**, `expect_layout_changed(class, why)`; only the listed classes' layout fields are masked, and any other difference is a finding. | §9.4 |
| D16 | **Version 1 stays in `inline namespace v0`.** Every addition is additive, `spec/api.md` §8.1 rule 4 reserves a new namespace for a change that breaks a promise, and none does. "Version 1" is an API level: `__slip_lib_meta` is raised, and each feature has a macro. | §14 |
| D17 | **New entities and written types are core.** A `prospective` entity (a namespace member or a local) is declared by one edit and spelled by others; declarators, attributes and types as written are nodes with their own fragment kinds. | §3.4, §5.2, §8.7 |

Rejected, each where it is discussed: a primitive per example
(`replace_by_branch`, `unwrap`, `wrap`, `remove_argument`); fragments as
token sequences that are parsed only where they land; fragments whose
own names are looked up at their definition; a lookup simulation inside
`spell`; a residual-expression primitive; `get_fact` in map within a
round; an order among observers; a normalising verifier. And, after
review 1: an exemption for a whole entity; a fold justification
inferred from the query history; a free-text waiver; one fold crate
shared by the host and the trusted base; a using-directive written as
a fragment.

## 2. The shape of the core

**The test for a primitive.** A function is in L1 only if it needs
something a transform cannot have: the subject's model (a query), the
effect channel (an edit, a fact, a report, a declared change), or a
check that must not be skippable (landings, separators, categories). A
function that can be written over the others is L2, however common. The
one exception is cost: a bulk form may be primitive when the loop it
replaces would run a hundred thousand host calls per translation unit,
and then a conformance test states that it equals the loop.

**Layers after this design.**

| Layer | Holds | Changes how |
|---|---|---|
| L0 | `__slip_*` operations over the one host call | with the host; private |
| L1 `<slip/meta.h>` | handles, the written tree, values and folds, code and fragments, the verbs, justifications, facts and guards, declared changes | `spec/api.md`, feature macros |
| L2 `<slip/view.h>`, `<slip/fold.h>`, `<slip/refactor.h>`, … | named shapes (`is_if`, `call_on`), algorithms (`simplify`, `relocate_namespace`) | ordinary C++; ships with Slip or with the user |
| L3 | the user's transform | the user's |

L2 is not privileged: every L2 function in §10 is written against L1
only, and a user can write its equal. That is the extension path (§12).

**Refusal, not approximation.** Every edit verb states preconditions.
A precondition that fails throws; nothing is requested. No verb has a
"best effort" mode, and no option turns a check off. Where a transform
wants the weaker edit it writes it: `fold::replace_by_branch` (§10.2)
catches the refusal of an unwrap and keeps the braces.

## 3. The written tree

### 3.1 Nodes

Version 0 has four sorts of `info`: entity, declaration, reference,
expression. Version 1 adds two, **statement** and **clause**, and makes
the last five the **nodes of the written tree**: what the source says,
as written, each with an extent.

```cpp
consteval bool is_statement(info);
consteval bool is_clause(info);     // a mem-initialiser, a base-specifier, a capture, a template argument, an attribute
consteval bool is_written_type(info);   // a type as written, or a declarator (§3.4)

enum class syntax : unsigned {      // open
  none = 0,
  // expressions
  name, member_access, call, construction, literal, unary, binary, assignment, conditional,
  cast, subscript, lambda, parenthesized, braced_list, new_expression, delete_expression,
  this_expression, throw_expression, size_query, other_expression,
  // statements
  compound, if_statement, switch_statement, case_label, while_statement, do_statement,
  for_statement, range_for_statement, return_statement, break_statement, continue_statement,
  goto_statement, label, expression_statement, declaration_statement, try_block, handler,
  null_statement, other_statement,
  // declarations
  namespace_definition, function_declaration, variable_declaration, member_declaration,
  class_definition, enum_definition, alias_declaration, using_declaration, using_directive,
  namespace_alias, template_declaration, parameter_declaration, enumerator, other_declaration,
  // clauses
  member_initializer, base_specifier, capture, template_argument, attribute,
  // written types and declarators (§3.4)
  type_specifier, type_id, pointer_declarator, reference_declarator, array_declarator,
  function_declarator, name_declarator,
};
enum class part : unsigned {        // open
  none = 0,
  // one node
  condition, then_branch, else_branch, body, init, increment, callee, object, left, right,
  operand, initializer, target, name, type, inner, return_type,
  // lists
  arguments, parameters, statements, members, bases, member_initializers, enumerators,
  captures, template_arguments, template_parameters, declarators, specifiers, qualifiers,
  attributes,
};
enum class op : unsigned { none = 0, logical_not, logical_and, logical_or, equal, not_equal,
                           address_of, dereference, comma, assign, other };   // open

consteval syntax syntax_of(info node);
consteval op     operator_of(info expression);            // the operator as written; `none` for what has none
consteval info   parent_node_of(info node);               // null for a top-level declaration
consteval part   part_of(info node);                      // which part of its parent it is
consteval info   child_of(info node, part);               // null when absent or when the part is a list
consteval std::vector<info> children_of(info node, part list);
consteval std::vector<info> children_of(info node);       // every child, in source order
consteval std::vector<info> nodes_of(syntax, info within = {});
consteval info   enclosing_declaration_of(info node);
```

1. **As written.** A node exists for what has an extent in the source.
   An implicit conversion, an implicit `this`, a temporary's
   materialisation, an implicit constructor call around a written
   initialiser: none is a node. The node for `fast_path_` in a member
   function is a `name`, not a member access with an invisible object.
   What the compiler added is asked of the node (`access_of`,
   `callee_of`, `type_entity_of`), never walked. In particular
   `operator_of` is the operator **as written**, and `callee_of` of an
   operator expression is the function it resolves to, or null for a
   built-in operator: `a && b` that calls a user's `operator&&` is a
   `binary` with `logical_and` *and* a callee, and it does not
   short-circuit. Code that reasons about evaluation asks both
   (`view::is_logical`, §10).
2. **A reference is a leaf.** The written name `a::b::f` is one node of
   sort reference; its parent is the expression it names (`name`,
   or `member_access` for the name after `.`), the clause it is the
   `target` of, or the declaration whose type or qualifier it is part
   of. `part_of` of a reference is `name`, `target` or `specifiers`.
3. **Every node has exactly one parent and one part**; `children_of(n)`
   is the disjoint union of the parts of `n` in source order;
   `parent_node_of(c) == n` and `part_of(c) == p` exactly for the `c` in
   `children_of(n, p)` or `child_of(n, p)`. A conformance case checks
   this identity over every node of a unit.
4. **Which parts a syntax has** is a table of the spec (one row per
   `syntax`). The ones this document uses: `if_statement` has
   `init`, `condition`, `then_branch`, `else_branch`; `compound` has
   `statements`; `call` and `construction` have `callee` (a call) and
   `arguments`; `member_access` has `object` and `name`; `binary` has
   `left` and `right`; `unary`, `parenthesized` and `cast` have
   `operand`; `conditional` has `condition`, `then_branch`,
   `else_branch`; a function declaration has `parameters`,
   `member_initializers` and `body`; a variable or member declaration
   has `initializer`; a `member_initializer` has `target` and
   `initializer`; a class definition has `bases` and `members`; a
   `namespace_definition` has `members`; a `lambda` has `captures`,
   `parameters`, `body`.
5. **A list is addressed as (owner, part).** There is no list sort and
   no list handle: `children_of(call, part::arguments)` is the elements,
   and the edit verbs of §4 take the owner and the part. Rejected: a
   `list` handle (one more sort, one more lifetime, and every use would
   start by naming the owner anyway).
6. **Templates.** The tree is the tree of the pattern, once. A node of
   a template has one parent whatever the instantiations; what a
   dependent name resolves to is asked per instantiation, as version 0
   does for references (`spec/api.md` §6.5).
7. **Macros.** A node whose tokens come from a macro expansion has the
   extent version 0's rules give (`spec/api.md` §5.4): tier 0 or 1, or
   a null extent. A node with a null extent is still a node: it can be
   read and walked, and no verb accepts it (§4.6).
8. `nodes_of(s, within)` is the nodes of one syntax, in source order,
   inside a node (the node itself included) or (null) in the unit. **Why primitive:** it is the
   selector that makes a coarse transform cheap; written over
   `children_of` it is a walk of the whole unit in the evaluator.
9. Errors: a null or forged handle is `invalid_handle`; an entity where
   a node is required is `wrong_kind`; a part the syntax does not have
   gives a null `info` or an empty sequence, not an error, so a walk
   need not know every syntax.

**Why primitive:** `syntax_of`, `operator_of`, `parent_node_of`,
`part_of`, `child_of`, `children_of` are the model. Everything named
after a construct is L2:

```cpp
// <slip/view.h>
consteval bool is_if(info n)        { return n && syntax_of(n) == syntax::if_statement; }
consteval info condition_of(info n) { return child_of(n, part::condition); }
```

Rejected: `is_if`, `condition_of`, `then_of`, `statements_of`,
`operands_of`, `object_of` as host functions (a host function and a
conformance section per construct, for ever; and the next construct
nobody thought of needs a release). `statements_of`, `operands_of` and
`object_of` stay reserved names and become L2 one-liners.

### 3.2 Constructions

A construction is a call (07 §2.1). `calls_to(constructor)` grows to
include every written construction that resolves to the constructor: a
variable's initialiser, a mem-initialiser, a functional cast, a
temporary, a `new` expression, a braced initialiser that calls it.
`callee_of` gives the constructor and `arguments_as_written` the
arguments. `syntax_of` is `construction`. What it initialises is its
parent: a variable or member declaration (`part_of` is `initializer`,
and `entity_of(parent)` is the variable) or a `member_initializer`
clause (and `referent_of(child_of(clause, part::target))` is the
member).

Growing `calls_to` is within version 0's promise (`spec/api.md` §6.7
rule 2: coverage grows) and is announced by a feature macro. An
aggregate initialisation and a trivial default-initialisation with
nothing written call no constructor and are not constructions.

### 3.3 Entities: the additions

```cpp
consteval bool is_class(info);  consteval bool is_constructor(info);  consteval bool is_data_member(info);
consteval bool is_operator(info function);                       // an overloaded operator or a literal operator
consteval std::vector<info> members_of(info scope_entity);       // direct members this unit declares
consteval info template_of(info entity);                         // the primary template of a specialisation, or null
consteval info type_entity_of(info variable_or_expression);      // the class or enumeration its type names, or null
consteval std::vector<info> variables_of(info type_entity);      // variables, members and parameters of that type
consteval std::vector<info> references_into(info scope_entity);  // written names that denote something inside it
consteval std::vector<info> references_within(info node_or_scope);   // written names that lie inside it
enum class found_by : unsigned { none = 0, unqualified, qualified, member, adl, both, builtin, injected };
consteval found_by how_found(info reference);
consteval bool is_dependency(info entity);   // this unit sees a declaration of it in a file the run may not edit
```

`type_entity_of` removes references and cv-qualifiers and gives a null
`info` for anything that is not then a class or an enumeration
(pointers, built-in types, dependent types). It is the whole of
*resolved* types in version 1; types as written are nodes (§3.4).

**Why primitive:** all are the model. `variables_of`,
`references_into` and `references_within` could be written as filters
over `nodes_of` and `references_to`; they are primitive for cost (§13)
and each has a conformance case that compares it with the filter.
`is_dependency` is the trusted base's own judgement
(`spec/verify.md` §2.1: a declaration in a read-only file, or a
specialisation of a dependency's template, or an implicit member of a
dependency's class), computed by the trusted base's function and given
to the transform, so that the two cannot differ. It is one unit's
view: "an entity that the dependency declares only in a header this
observer does not include is owned here", which is why §10.1 folds it.
`is_operator(function)` is true for an overloaded operator and a
literal operator.

### 3.4 Written types, declarators and attributes

Review 1 showed three transforms (hoist a loop bound, infer
`[[nodiscard]]`, virtual dispatch to a variant) stopped by the same
thing: parts of a declaration that were not nodes. They are core.

1. **A declarator is a node.** In `int *p = 0, **q;` the declaration
   has `declarators`, two elements. Each is a chain: `pointer_declarator`
   (part `inner`) down to a `name_declarator` (part `name`, the
   declaring name), with `initializer` on the outermost. `array_declarator`
   has `inner` and its bound as `operand`; `function_declarator` has
   `inner`, `parameters`, `qualifiers` and `return_type` when trailing.
   So "make `Shape *p` a `Shape p`" is
   `replace(pointer, copy(child_of(pointer, part::inner)))`, and adding
   a declarator is `insert(back_of(decl, part::declarators), …)`.
2. **A type as written is a node.** `type_specifier` is the type part
   of a declaration's specifiers (a named type with its template
   arguments, a built-in type, `auto`, `decltype(…)`), with
   `qualifiers` and, for a named type, the reference as `name` and
   `template_arguments`. `type_id` is a complete written type with one
   extent: a template argument, the operand of a cast, `sizeof` or
   `new`, the right of an alias, a trailing return type. It has a
   `type` (its specifier) and an `inner` chain of abstract declarators.
   `child_of(declaration, part::type)` is the declaration's type
   specifier.
3. A type whose written form is not contiguous (`int (*f)(int)`) is
   never one node: it is a specifier and a declarator chain, and edits
   are made on those. There is no "replace the type of `f`" verb, and
   that is deliberate: it would have to move tokens round the name.
   `override` and `final` after a function declarator are elements of
   its `qualifiers` list, with `const`, the ref-qualifier and
   `noexcept`; `virtual`, `static`, `constexpr`, `inline` are in the
   declaration's `specifiers`.
4. **Attributes are a list.** A declaration and a statement have
   `attributes`: the elements are `attribute` clauses (`identifier_of`
   gives the name, with its namespace). An inserted attribute joins an
   existing `[[ ]]` or, when there is none, gets its own at the place
   the grammar gives the declaration's attributes (§4.5).
5. Semantic types stay small: `type_entity_of`, and the type
   comparison the host does itself at a landing (§4.3). A transform
   edits types as written; it does not compute with types as resolved.

Kiln: declarators and named type specifiers are at the pin through
declaration extents and the written-reference table; everything else
is request KR13 (§15), with null extents until it lands.

## 4. Structural edits

### 4.1 The verbs

```cpp
struct edit_options {           // extensible
  group atomic = {};
  std::string_view note = {};
  guard when = {};              // §8; the default guard is "always"
  justification because = {};   // §7.3: why what this edit drops may go
  int order = 0;                // §4.5 rule 4: among inserts at one position
};
struct stance_options { guard when = {}; };
class position;                 // a place between nodes
consteval position before(info node);
consteval position after(info node);
consteval position front_of(info owner, part list);
consteval position back_of(info owner, part list);

consteval void replace(info node, code, edit_options = {});
consteval void remove(info node, edit_options = {});
consteval void insert(position, code, edit_options = {});
consteval void reorder(info owner, part list, std::span<const unsigned> order, edit_options = {});
consteval void requalify(std::span<const info> references, edit_options = {});   // §6
consteval void reopen(info member, code namespace_name, edit_options = {});      // §4.9
consteval guard insert_using_directive(position, info namespace_entity, edit_options = {});   // §6.4
consteval void keep(info node, std::string_view why, stance_options = {});
consteval void refuse(info node, std::string_view why, stance_options = {});

consteval code copy(info owner, part list);   // the elements of a list, as a sequence (§5.1)
```

Version 0's `replace(range, code, options)` stays as it is: it is the
form with no structure and no check but `is_editable`, and it is what
the verbs lower to.

| The brief's primitive | Is written | Why it is, or is not, a verb |
|---|---|---|
| remove a statement | `remove(s)` | verb: needs the list lowering of §4.5 and the checks of §4.3 |
| remove a list element with its separator | `remove(element)` | the same verb; the element's `part_of` says which list |
| unwrap a block | `replace(s, copy(block, part::statements))` | **not a verb**: the landing checks (§4.4) belong to *declarations landing in a scope*, which also happens on `insert` and on a fragment with a `statements` hole. A function `unwrap` would check one of three doors |
| replace a node by a node, or by a copy | `replace(n, copy(m))` | verb: version 0's `replace` given a node, with the category and type checks of §4.3 |
| reorder a list | `reorder(owner, part, order)` | verb: `order[i]` is the index of the element that goes to place `i`. It could be written as `replace` of each element by a copy of another; it is a verb so that separators, comments and a simultaneous `remove` in the same list are handled in one place (§4.5) |
| wrap `f(x)` as `g(f(x))` | `replace(call, expression<"${g}(${x})">(spell(g), copy(call)))` | **not a verb**: it is `replace` with a code that copies the node it replaces. The host recognises that shape and records it as a wrap (§4.7) |
| insert | `insert(position, code)` | verb: reserved by version 0; needs separators and the checks of §4.3 and §4.4 |
| put a namespace member under another namespace name, in place | `reopen(member, name)` | verb (review 1, MF5): the closing and opening braces it writes belong to *runs* of neighbouring members, decided in reduce like a list (§4.9). Written as remove-and-insert it reordered declarations and was not atomic |
| add `using namespace N;` | `insert_using_directive(position, N)` | verb (review 1, MF3): a directive changes what every later unqualified name finds, in every unit that sees the place. Only reduce can prove that it captures nothing, and the verb returns the guard under which it was proved (§6.4) |
| stances | `keep(n, why, {.when})`, `refuse(n, why, {.when})` | verbs: version 0's claim stances (`spec/edits.md` §4) given to transforms. `keep`: "I examined this and it must stay as it is", which objects to another's edit of it; `refuse`: "this needs an edit I cannot make", which is a finding of the run. Both take a guard: a stance whose guard is false does not exist (§8.4) |

### 4.2 The error model

```cpp
enum class errc : unsigned { /* version 0's six, */ refused = 7 };
enum class refusal : unsigned {     // open
  none = 0, macro_body, pasted, crossing, directive, not_owned, rebuilt,
  shadowing, lifetime, jump, category, separator, type, unproven, dependent, other,
};
class error { /* version 0's members, */ constexpr refusal why() const noexcept; };
```

1. A verb whose precondition fails throws `error` with `refused` and a
   reason. It has had no effect (`spec/api.md` §4 rule 3). The message
   names the site and the cause, for a person.
2. Uncaught, it fails the run as any error does. Caught, the transform
   chooses: a weaker edit, a report, a `refuse` stance, a contribution
   to a fact that blocks the group (§10.2 does each of these).
3. `not_editable` remains what version 0 says for `replace(range, …)`.
   The verbs on nodes give `refused` with the tier's reason
   (`macro_body`, `pasted`, `crossing`, `not_owned`), so that one
   `catch` serves.
4. **Bulk forms do not throw per element.** `requalify(span)` records,
   for each reference it cannot serve, a `refuse` stance and a report
   at the site, and goes on; it throws only for misuse of the call.
   Reason: a run over a hundred thousand references must not stop at
   the first macro, and must not lose it either.
5. Two refusals are raised in **reduce**, where no transform is
   running: `list_differs` (§4.5) and a directive that cannot be
   proved (§6.4, which is not a failure: its guard is false). A reduce
   refusal is a finding of the run at the site, and the edits of the
   claim's group are not made.
6. Rejected: a `can_replace(…)` query beside each verb (two functions
   to keep equal, and the check is the costly part); returning a status
   from verbs (a transform that ignores it has edited approximately in
   its own mind; an exception cannot be ignored silently).

### 4.3 Preconditions common to all verbs

| Check | Fails with | Notes |
|---|---|---|
| the node has an extent, tier 0 or 1, in an owned file | `macro_body`, `pasted`, `crossing`, `not_owned` | §4.6 |
| no preprocessor directive lies inside the bytes the edit will delete or move, except inside a copied node | `directive` | an `#if` inside a removed argument list would be removed with it |
| the node is not one the compiler rebuilt (a rewritten operator, a defaulted comparison's synthesised call) | `rebuilt` | it has no written form to edit |
| **category**: what lands fits the place. An expression place takes `expression`; a statement place takes `statement`, or `statements` if the place is an element of a statement sequence; a list place takes an element of that list's kind (`element` code made by `copy` of a clause, or the list's own category: `expression` for arguments, `declarator`, `attribute`, `specifier`); a declaration place takes `declaration` or `declarations`; a written-type place takes `type` | `category` | `raw` code (§5.1) is accepted anywhere and counted |
| **type**, when an expression is replaced by exactly one copy of an expression, a literal or a `spell`: the new one has the old one's type **and value category, as the place sees them**. Where the place takes a prvalue of scalar type, an lvalue of that type is the same thing to it (the lvalue-to-rvalue conversion is applied either way): a literal replaced by the name of a constant passes. Where the place uses the expression as an lvalue, or the type is a class or array type, the categories must be equal | `type` | an lvalue replaced by a prvalue where the place binds a reference or takes an address changes overload resolution and lifetime; it is refused. A fragment's type is not known in map; it is the hole's type at the destination (§9.2) |
| **templated entities** (review 2, MF1; review 3, MF4): a site in a templated entity (a template, a member of a class template, a generic lambda, a local class or lambda inside any of these: anything that has a pattern) is refused if the replaced node, or **any piece that lands** (a copy, a fragment, a `spell`, a `declare`), **contains an instantiation-dependent expression or type**. That is defined for every kind of node, statements included: some expression or type inside it, at any depth, is instantiation-dependent in the standard's sense | `dependent` | a hole of dependent type proves nothing (`g(t + 1)` to `g(t)` has "the same type"). A read of a member of the current instantiation is dependent, so a member that a specialisation may redefine is refused too. **And the place counts** (review 4, blocker 1): a site is refused if its hole **sits under an instantiation-dependent expression**, anywhere up to its full-expression (`g(t, kZero)` to `g(t, 0)`: the hole is not dependent, the call is, it has no callee to compare, and a specialisation outside the database can choose another `g` for a null pointer constant); and a statement site that changes what is in scope afterwards is refused if a dependent unqualified name after the landing could find what it added or lose what it removed. How the specialisations of an accepted site are compared is §9.2. `requalify`, `spell` and `identifier` edits make no site and are unaffected |
| **justification**: an edit with `.because` has the shape its claim names (§7.3), and the host's own fold agrees with the claim | `invalid_argument` for the shape, `unproven` for the fold | the trusted base derives it again (§9.3) |
| **precedence**: never fails. The host puts parentheses round an expression fill unless the place provably needs none: the fill is a primary or postfix expression; or its outermost operator binds more tightly than the place requires; or equally tightly on the side the operator's associativity allows. A fill that lands as a template argument and holds `>` or `>>` at its top level is parenthesised. `raw` fills in expression holes are always parenthesised | — | the place's requirement comes from the parent node, or from the fragment's parse |

**Tokens never merge.** Apply (not the transform) puts one space
between the last token before an edit and its first token, and between
its last and the next, whenever writing them adjacent would lex
differently from writing them apart: `&` and `&c`, `-` and `-1`, `>`
and `>`, an identifier and an identifier, a number and an identifier.
The test is on the two tokens' spellings, by the lexer's maximal-munch
rule, and it is the trusted base's as well: the post-image is lexed
again in verify.

### 4.4 Declarations landing in a scope: the landing checks

Three things can change what a name means without any name being
edited: a declaration that arrives in a scope, a declaration whose
scope grows, and a declaration that a transform invents. The host
checks all three at the **landing**, whatever verb caused it.

When code lands as elements of a statement sequence `S` (or as members
of a class or namespace `S`), let `N` be the set of names it declares
directly there: the declaring names of copied statements that were in
a nested scope `B`, the names of `declare(e)` fills (§5.2), and the
`identifier` fills of `name` holes. A declarator or declaration that
lands inside a statement's own scope (the init-statement of a `for` or
an `if`, a condition) has that statement as `S`; one that joins an
existing declaration statement has the sequence that holds it.

| | Check | Fails with |
|---|---|---|
| H1 | no identifier of `N` occurs as an identifier token in `S` outside what landed (the expanded token stream, so a macro's tokens count), nor names a parameter of the function when `S` is its body, nor a declaration in the condition or init-statement of the statement `S` is the body of. For a class or namespace `S`: no identifier of `N` is declared in `S` in this observer (other observers: the post-image parse and R5 of §6.2) | `shadowing` |
| H2 | no object declared in copied statements **whose scope changes** has a non-trivial destructor, and no reference there extends a temporary that has one, unless the landing is at the end of `S`. A structured binding counts by its **hidden object** (`auto [a, b] = f();` declares an unnamed object of `f()`'s type, or a reference that extends it) | `lifetime` |
| H3 | if `N` is not empty: `S` is not the body of a `switch`, and no label lies in `S` | `jump` |
| H4 | the copied statements hold no using-directive (a directive lands only by its own verb, §6.4) | `shadowing` |

H1 is the operator's requirement (07 §2.1): shadowing on unwrap is
**detected and diagnosed, not fixed**. It is a token check and not a
lookup: it refuses some landings that would have been right (the same
identifier used for a member after `.`), and never accepts one that
changes what a name means, including a dependent name in a template,
which no lookup at the pin could decide. A scope's end is the end of
`S`, so nothing outside `S` can be affected. Names *used* in the landed
code resolve as before: `S` encloses `B`, and H1 says nothing in
`S` declares a name that `B`'s own declarations hid. The same check
is what makes a new local sound: `hoist` (§11.7) declares `e` in the
sequence that holds the loop, and H1 refuses if `e` occurs anywhere
in that sequence.

H1 is necessary for the transform and not sufficient for the proof.
The proof is the alignment of §9.2: every name outside the landed
code must still resolve to the same declaration, and the trusted base
checks that itself. H2 and H3 are checked again by the trusted base
(§9.2 rule 6) or the landing is listed.

**Why in the host:** the checks need the expanded tokens and destructor
triviality, and they must not be skippable. They are attached to the
landing, so `insert(after(s), copy(block, part::statements))` and a
fragment `statement<"${a:statements} ${b:statements}">` are checked the
same.

A statement that is the whole body of an `if`, a loop or a label cannot
be removed, and cannot be replaced by a sequence that is not exactly one
statement: `category`. L2 then writes the null statement or keeps the
braces (§10.2).

### 4.5 Lists: a claim per element, lowered in reduce

A list is `arguments`, `parameters`, `statements`, `members`, `bases`,
`member_initializers`, `enumerators`, `captures`, `template_arguments`,
`template_parameters`, `declarators`, `specifiers`, `qualifiers` or
`attributes` of an owner.

**The problem that makes this primitive.** Removing argument 2 is "the
bytes of the argument and the comma before it". Removing arguments 1
and 2 by two such byte edits overlaps or leaves a comma, depending on
which comma each took. The two removals may come from two observers,
two transforms, or one transform under two guards that reduce decides.
No lowering in map is right for all of these.

**So map records list claims, not byte edits.** A list claim is: the
list's place (its owner's extent and the part); **the observer's view
of the list**; the element's extent; the operation (remove, replace,
insert at a position, or the list's permutation); the guard; the
group. The view is: the extent of each element in order; the place of
each separator token; the brackets and the introducer, each present or
absent; a bit per gap that says whether a preprocessor directive lies
in it; and the marks of §4.5.2. It is stored once per (observer, list)
and shared by that observer's claims on the list.

**Views must agree.** Reduce, before it lowers a list, compares the
views of all the claims on it. Two observers that parsed the list
differently (an argument under `#if`, a parameter that one
configuration does not have) give different views: the list is refused
with `list_differs`, a finding that names both observers, and no claim
on it is lowered. An observer that makes no claim on the list has no
vote, as everywhere (§8.4); its protection is its own verification of
the post-image. The directive bits make the common case cheap to
state: a list with no directive inside it has one view in every
observer that sees those bytes, because its tokens are the same.

After guards are decided (§8) and equal claims collapsed, reduce
lowers each list once:

1. Removed elements form runs. A run that does not reach the end is
   deleted from the start of its first element to the start of the next
   kept element. A run that reaches the end is deleted from the end of
   the last kept element before it to the end of its last element.
2. If no element remains, the list's interior is deleted, and with it
   the **introducer** of a list that has one: the `:` of a
   mem-initialiser list or of a base clause, the `[[` and `]]` of an
   attribute-specifier. Brackets stay (`f()`, `[]`, and `<>` of
   template **arguments**). An enumeration, a class body and a block
   may become empty.
3. An inserted element takes a separator from the list's kind (`,` and
   a space; a new line with the indentation of its neighbour for
   statements and members; a space for specifiers) and, when the list
   had no element, its introducer and, for attributes, a place: before
   the declaration's first specifier.
4. **Several inserts at one position** land in the order of (the
   transform's place in the run's order; `edit_options::order`,
   ascending; the **content key** of the inserted code: the trusted
   digest of its pieces in stable terms). Equal claims (same position,
   same order, same content) from several observers collapse as
   always. Nothing here depends on an observer: revision 2 used the
   sequence number of the call within one evaluation, which differs
   between two observers that see different amounts of a header
   (review 2, MF3: spurious `divergent`, or duplicates). No handle's
   number and no `operator<=>` on `info` ever reaches an effect
   (§13.4). A transform that needs two equal elements at one position
   gives them different `order` values.
5. A permutation rewrites the interior: the elements in the new order,
   each a copy by reference (edits inside an element are carried,
   `spec/api.md` §7.1 rule 3), the separators and the comments between
   them kept in their places. A permutation and a removal in one list
   compose (the permutation is applied to what remains). Two different
   permutations of one list are `divergent`.
6. A statement or member that is alone on its lines goes with its
   lines; a comment on the same line after it goes with it; comments on
   the lines before it stay.
7. **An optional part** is removed with what introduces it: `remove`
   of an `else_branch` takes the `else`; of an `initializer`, its `=`
   or its brackets; of a default argument, its `=`. The introducer is
   found from the neighbours and not from a recorded location: `else`
   is the last token before the else branch's first token; `=` is the
   last token before the initialiser's first. It must be a plain token
   of the node's tier (`separator` otherwise), and the token found
   must be the expected one or the node has no removable form
   (`rebuilt`).
8. What comes out is ordinary version 0 edits, one per run, and then
   version 0's rules apply unchanged (overlap, buried, carried).

#### 4.5.1 Preconditions, in map

The element's separator tokens are plain tokens of the same tier as
the element (`separator` otherwise: a comma that comes from a macro,
`__VA_OPT__`); the directive rule of §4.3; a parameter may be removed
only at a declaration (its uses are the transform's business); a
removed base, capture or enumerator is removed as written and what its
absence breaks is found by the post-image parse.

#### 4.5.2 Packs, variadics and template parameters

- A pack expansion (`args...`, `Ts...`) is **one element**, whatever it
  expands to. Removing "argument 2" of a call whose written argument 1
  is a pack is the transform's mistake to avoid: indices are of
  written elements, and `arguments_as_written` says which are packs.
- The C variadic tail (`, ...` or ` ...` of a parameter list) is not an
  element. The view marks it; lowering keeps it and its comma when a
  parameter remains, and keeps `...` alone when none does.
- A template **parameter** list may not become empty: `template <>`
  is an explicit specialisation, another construct. Removing its last
  parameter is refused in reduce (`category`). A template argument
  list may become empty (`T<>`).
- A trailing comma (enumerators, braced lists) is a separator with no
  element after it; the view marks it and lowering keeps it as found.

A single `remove` of one statement lowers to one edit; the claim form
costs one view of the sequence, and a statement sequence's view holds
only the two neighbours (statements have no separator to share).
Removal of a declarator in `int a, b;` is the same mechanism on
`declarators`; when no declarator remains the whole declaration goes.

### 4.6 Macros

By the tiers of [04](04-macros-and-configurations.md) and
`spec/api.md` §5.4. "At the expansion" means the edit is in the file
at the invocation; "at the definition" means in the macro's replacement
list.

| The node's tokens | `replace`, `remove`, `reorder`, `insert` |
|---|---|
| in a file, containing whole macro invocations (tier 0) | edited at the expansion; the invocations inside are carried as written |
| all from one macro argument (tier 1) | edited inside the argument, at the expansion. Every substitution of that argument is an observer of the edit: if the parameter is used twice and the node is not the same in both, `crossing` |
| a list whose elements are tier 0 or 1 and whose separator or bracket comes from a macro | `separator` |
| partly from an argument and partly not, or from two arguments (tier X) | `crossing` |
| from a macro's body (tier 2) | **version 1: refused**, `macro_body`. Editing at the definition, with every expansion a voter, is research that follows M4 (§17, the coordinator's ruling on Q10) |
| pasted or stringised (tier 3) | `pasted` |
| all from one macro argument whose parameter is **also stringised** in the macro's body (`assert(x)`: `#x`) | `pasted`: the edit would change the string the program prints. Review 2 |
| in a macro argument that this configuration expands to nothing (`assert(legacy::ok(x))` under `NDEBUG`) | there is no node, so nothing is edited. For each declared relocation, map **reports** (severity `review`) every identifier token in such uncovered argument bytes that spells a relocated namespace or a member the run renames: the bytes another configuration will parse |

`requalify`, `spell` and `reopen` follow the same table. For the
namespace migration this is the measured case:
[04](04-macros-and-configurations.md) puts most references in LLVM at
tiers 0 and 1; tier 2 is refused per site and is one of the four
things that drive the refusal rate (§6.6).

A code value never holds a macro name of the subject, except inside a
copy: a fragment's text may not name one (§5.2 rule 4), and a
justified drop may not contain an invocation (§9.3).

### 4.7 Wrap, and copies of the replaced node

`replace(n, c)` where `c` holds exactly one `copy(n)` is a **wrap**:
the edit says what goes round `n`, not what goes instead of it. Reduce
keeps a wrap as (prefix, the node, suffix). Consequences:

- a wrap and an edit *properly inside* `n` compose (version 0 already);
- a wrap and a copy of `n` elsewhere compose: the copy carries the
  inside of `n`, not the wrap (the wrap is of that place);
- a wrap and a plain replacement of exactly `n` are `divergent`, as
  version 0 has it. Revision 1 composed them ("the replacement is what
  is wrapped"); review 1 showed that this contradicts the wrap's own
  copy obligation, which says the wrapped code is `n` unchanged. A
  transform that wants both writes one edit;
- two different wraps of one node are `divergent`: nothing orders
  them. A transform that wants `h(g(f(x)))` writes it as one.

**Why not a verb:** the meaning is fully in `replace` and `copy`; the
host only has to stop treating the shape as a conflict with what is
inside it.

### 4.8 Layout

A copy keeps its bytes. When a copy of whole lines lands at another
indentation (an unwrapped block), apply re-indents it: the leading
white space of each line that begins between tokens is shifted by the
difference of the two places' indentations. Lines that begin inside a
token (a raw string, a block comment) are not touched. It is staged
(package API-E6); before it lands an unwrapped block keeps its inner
indentation, which is ugly and correct.

### 4.9 `reopen`: a member under another namespace name, in place

```cpp
consteval void reopen(info member, code namespace_name, edit_options = {});
```

`member` is a declaration that is directly a member of a namespace
definition. After the edit that declaration is, at the same place in
the file and in the same order among its neighbours, a member of the
namespace `namespace_name` (category `name`, from `spell`, so §6
decides its text) and no longer of the definition that held it:

```cpp
namespace legacy { A a; struct dep_t; B b; }
// reopen(dep_t's declaration, spell(legacy)) while the block is renamed to acme:
namespace acme { A a; } namespace legacy { struct dep_t; } namespace acme { B b; }
```

1. A reopen is a claim on (the namespace definition's `members` list,
   the member), with the list's view (§4.5), lowered in reduce after
   guards are decided: maximal runs of neighbouring members reopened
   under the same name share one closing and one opening. A run at the
   start or the end of the definition does not leave an empty block
   behind: the definition's own opening or closing is moved instead. This
   holds at **every level** of the chain rule 2 closes, not only the
   outermost (WP-194 fix round 1, ruling 7): a run first in a nested
   definition closes and reopens only the levels above it, its leading half
   placed before the nested opening, and one last in it likewise after the
   nested closing; at the start (end) of every level no leading (trailing)
   half is written. A level whose opening a macro writes cannot be moved
   and gets its half. (`09`'s migration keeps its own M4, root level only,
   and calls the routine in that mode.)
2. What is closed and opened is the whole chain of enclosing namespace
   definitions up to the one the edit's name replaces, each reopened
   after the run with its name **as the caller decides it**, each name
   component carrying its key (`identifier` pieces). Attributes and
   `inline` of a closed definition are repeated on its reopening.
   *Amended by WP-194 fix round 1 (ruling 7):* revision 1 said "as the
   same reduce decides it (a rename of the block under another guard is
   composed, not conflicted)". The routine runs in map on a parsed unit,
   and its one caller, the migration, has one site deciding the root's
   name (the block claims, `plan_blocks`), whose decision (rename, or keep
   under M4) the wraps take; so the names are given. Lowering the reopen
   in reduce, composed with a rename under another guard, is the
   follow-up package recorded in `docs/wp/WP-194.md` ("Fix round 1",
   follow-ups); until it lands, a script's `reopen` under a guard the
   rename does not share is not offered.
3. **The member's bytes are not touched and not moved.** So a
   directive inside the member is irrelevant, comments stay where they
   were, and the order of declarations in the file is the order it
   had. A directive *between* members is where a run stops: a run
   never spans one (the braces written on one side of an `#if` would
   not be seen on the other), and a member that an `#if` cuts through
   is refused (`directive`).
4. Preconditions: the definition's braces and name are tier 0, or
   written by a macro whose whole expansion chain is in owned files and
   whose header is exactly `[inline] namespace name {` (WP-194 fix round 1,
   ruling 7), in an owned file (`macro_body` otherwise:
   `_LIBCPP_BEGIN_NAMESPACE_STD`); the member is not in a linkage
   specification inside the namespace (`category`). Every opening of the
   chain is in an owned file.

   The refusals, by the wire's reason (`spec/edits.md` §4.2): one
   vocabulary, the wire's, with this mapping from the names above.

   | This section | Wire reason | When |
   |---|---|---|
   | `macro_body` | `macro_body` | an opening's braces, name or header written by a macro outside the owned files, or by an owned one whose header is not exactly `[inline] namespace name {` |
   | `directive` (rule 3) | `conditional_split` | the run's two halves would be in different conditional groups, or a member is cut by an `#if` |
   | `directive` (rule 3) | `directive` | a copied header holds a directive or `_Pragma`; an `#include` member's line has no line ending |
   | `category` | `linkage_block` | the member is in a linkage specification or `export` block inside the namespace |
   | (precondition: owned) | `not_owned` | an opening of the chain is in a file that is not owned |
   | (rule 3: the member's bytes) | `crossing` | the member's extent is not a file range |
5. It replaces revision 1's `remove(member)` plus
   `insert(after(block), …)`, which moved the member to after the
   block (declaration order changed, which can change meaning), was
   two edits with no atomicity between them, and refused any member
   holding a directive.

**Why primitive:** like a list removal, the bytes written depend on
what the neighbours do under guards that only reduce decides.

## 5. New code: categories, literals, fragments

### 5.1 A code value has a category

```cpp
enum class category : unsigned {    // open
  raw = 0, expression, statement, statements, declaration, declarations, type, name, arguments,
  specifier, declarator, attribute, element,
};
consteval category category_of(code);
consteval code literal(value);              // §7.1: a boolean, an integer or a string, as a literal
consteval code copy(info owner, part list); // the elements of a list
consteval code declare(info prospective_entity);   // its name, at the place that declares it (§8.7)
```

| Made by | Category |
|---|---|
| `copy(node)` | the node's: `expression`, `statement`, `declaration`, `type` (a written type), `declarator`, `attribute`; any other clause copies as `element`, which lands only in a list of the kind it came from (a mem-initialiser into mem-initialisers). A reference copies as `name`, with the reference's own spelled obligation. No copy of a node is `raw` |
| `copy(owner, part)` | `statements`, `declarations` or `arguments`, by the list |
| `spell(e)` | `name`; a **use** of the entity. It fills an expression, type, namespace, member or template hole |
| `declare(e)` | `name`; the **declaring** name of a prospective entity. It fills a `name` hole |
| `identifier(s)` | `name`; a name being declared that nothing else in the run will spell (a parameter, an enumerator) |
| `literal(v)` | `expression` |
| a fragment (§5.2) | the one its template names |
| `text(s)`, `cat(...)`, `copy(range)` | `raw` |

The category is what §4.3 checks at a landing and what a hole accepts.
`raw` is the escape hatch: accepted everywhere, **counted** per run and
per transform (`counter raw-code`, in the run output and the report),
and never the reason an edit is refused. A transform whose count is not
zero has found a gap; §12 says what happens to it.

### 5.2 Fragments

```cpp
template <fixed_text Text, class... Fills> consteval code expression(const Fills&...);
template <fixed_text Text, class... Fills> consteval code statement(const Fills&...);
template <fixed_text Text, class... Fills> consteval code declaration(const Fills&...);
template <fixed_text Text, class... Fills> consteval code type(const Fills&...);
template <fixed_text Text, class... Fills> consteval code declarator(const Fills&...);
template <fixed_text Text, class... Fills> consteval code specifier(const Fills&...);
template <fixed_text Text, class... Fills> consteval code attribute(const Fills&...);

replace(call, expression<"${g}(${x})">(spell(g), copy(call)));
replace(e,    expression<"static_cast<bool>(${x})">(copy(kept)));
insert(after(block), declaration<"namespace ${ns:namespace} { ${m:declaration} }">(spell(ns), copy(member)));
replace(s,    statement<";">());
insert(back_of(decl, part::declarators), declarator<"${e:name} = ${init}">(declare(e), copy(bound)));
insert(back_of(fn, part::attributes),   attribute<"nodiscard">());
replace(base_type, type<"${v:template}<${alts:template_arguments}>">(spell(variant), alternatives));
```

1. The text is a string literal as a template argument (`fixed_text` is
   a structural class; Kiln has class-type template parameters at the
   pin). It is a value of the transform's compilation, so it can be
   examined when the transform is compiled, and it cannot be assembled
   at run time: **there is no way to make a fragment from a `std::string`**.
2. **A hole** is `${name}` or `${name:kind}`. A hole name may occur
   more than once; each occurrence gets the same fill. Fills are given
   in the order of each name's first occurrence.
3. **A fill is a `code`**, or a sequence of `code` for a list hole.
   Nothing converts implicitly: an `info` is not a fill, because
   `spell(e)` (name it) and `copy(n)` (carry its text) are different
   requests and the transform must say which. The kinds:

   | Hole kind | Stands where | Accepts |
   |---|---|---|
   | `expression` (the default) | an expression | category `expression` (a copy, a literal, a fragment); `spell` of a variable, function or enumerator |
   | `type` | a type | category `type`; `spell` of a type. `~${t:type}` names a destructor |
   | `namespace` | a namespace name | `spell` of a namespace |
   | `template` | a template name before `<` | `spell` of a template |
   | `template_arguments` | between `<` and `>` | a sequence; each element `type` or `expression` |
   | `member` | after `.` or `->`, and as a designator `.${f:member} =` | `spell` of a non-static member (it prints the member's identifier and carries the obligation that the access names that member) |
   | `name` | an identifier being declared | `declare(e)`, `identifier(s)` |
   | `statement`, `statements`, `declaration`, `declarations`, `arguments` | the same | the same category, or its singular |

   Any hole also accepts `raw`, counted. A fill of the wrong category
   throws `invalid_argument` when the fragment is made.
4. **No name of its own.** Outside holes the text may hold keywords,
   literals, operators and punctuation, and nothing that is looked up.
   So `std::move(${x})` is not a fragment;
   `expression<"${move}(${x})">(spell(std_move), copy(x))` is, with
   `std_move` from `lookup("std::move")`. **A fragment has no names of
   its own**, so there is nothing to look up at its definition, at the
   destination or anywhere. Every name arrives through `spell`, which
   is checked at the place it lands (`spec/api.md` §7.2, the spelled
   obligation), or through `declare` and `identifier`, which declare.

   What that means token by token (review 1, MF9: "identifier that is
   not a keyword" was wrong in seven ways):

   | Token outside a hole | Rule |
   |---|---|
   | a keyword, an alternative token (`and`, `not`) | allowed |
   | an identifier with special meaning where it stands: `override`, `final`, `import`, `module` | allowed there; the load-time parse decides whether it stood there |
   | an attribute name, with its namespace, inside `[[ ]]` or an `attribute<>` fragment | allowed: attributes are not looked up. Its arguments follow these rules again |
   | a literal | allowed, unless it has a user-defined suffix: a suffix is a lookup of `operator""`. Write the call with a `spell` |
   | an identifier after `.` or `->` | not allowed; a `member` hole |
   | a designator's identifier | not allowed; a `member` hole |
   | a macro name of the subject | cannot be recognised when the transform is compiled, and is **refused at load in version 1**: the pattern parse sees an identifier. A `macro` hole spelled through the preprocessing record is §17 |
   | `this` | allowed; it is a keyword, and the destination decides whether there is one |
   | any other identifier | ill-formed |
5. **Two checkers, one authority.** The check when the transform is
   compiled is a small lexer in `<slip/meta.h>`: it is a conservative
   approximation (it knows keywords, literal syntax, `[[`, and holes),
   and it exists to give an error at the fragment's line. **The
   authority is the parse at load** (§5.4): the fragment is parsed as a
   pattern, and it is accepted only if that parse *looked up no name*
   outside what stands for a hole. That is a property of the parse, not
   of a token list, so a contextual keyword or a construct this table
   forgot cannot slip through: either the parser asked for a name
   (rejected) or it did not.
6. **A declared name is an entity.** `declare(e)` in a `name` hole
   makes the landing a declaration of the prospective entity `e`
   (§8.7): the landing checks of §4.4 apply, `expect_created(e, why)`
   declares it to the verifier, and every *use* elsewhere is
   `spell(e)`, in this edit or in another, in this unit or in another.
   A `name` hole that occurs again in the same fragment is, there, a
   use of the name it declared (`${m:name}` as a parameter and then as
   an argument, §11.1). Version 1 has no fresh-name generator;
   uniqueness is the transform's to choose and H1's to check.
7. The result's category is the template's. A `statement` fragment
   whose text is several statements is ill-formed (write
   `${a:statements}` holes inside a compound, or make two).
   `declarator<>` is one init-declarator (`${e:name} = ${v}`,
   `*${p:name}`); `specifier<"noexcept">()` is one keyword specifier
   or qualifier; `attribute<"nodiscard">()` is one attribute without
   its brackets (the list supplies them, §4.5).
8. **Template-ids** are written with two holes: `${t:template}<${a:template_arguments}>`.
   A non-type argument written in the text (`<3>`) is allowed as a
   literal; an argument that is an expression of the subject is a fill.

**Why primitive:** a fragment is the only way to make code that is not
a copy, a name or a literal. Without it every new token would be
`text`.

### 5.3 Against the C++29 proposals

| | Parsed | Names bound | Our use |
|---|---|---|---|
| Token sequences (P3294 and its successors) | where injected | where injected, by the tokens' own lookup there | rejected as the model: a sequence can be any tokens, so nothing is known before it lands, and a name in it means whatever the landing place makes of it |
| Fragments (P1717, P2237) | at the definition, as a class, namespace, statement or expression fragment | at the definition, with captured values for holes | closer; rejected for names: the definition is in the *transform's* universe ([01](01-transform-api.md) §3), where the subject's names do not exist |
| This design | when the transform is compiled (shape) and loaded (grammar) | never by the fragment; by `spell` at the landing | |

The spelling borrows from both where it costs nothing: a hole is a
splice of a value, and the text is what a `^^{ ... }` literal would
hold. If Kiln gains token-sequence literals as values (KS4 of
[05](05-kiln-interface.md)), `expression<"...">` gains a second
spelling and keeps this meaning; the names of §5.2 are provisional for
that reason (§14).

### 5.4 How far "ill-formed code does not compile" goes

| Checked | When | How |
|---|---|---|
| holes well-formed; hole count equals fill count; a sequence fill only for a list hole; brackets balanced; the token table of §5.2 rule 4 | **the transform is compiled** | `consteval` code in `<slip/meta.h>` over the text, ending in `static_assert`. A real compile error at the fragment, with the hole or the identifier named. Conservative: it may accept what load rejects |
| the text is of its template's grammar, and its parse looks up no name | **the transform is loaded**, before any subject is parsed | the pattern parse below. The same parse gives each hole's required precedence (§4.3) and the fragment's **shape** |
| the fills' categories | the fragment is made (a run) | §5.2 rule 3; `invalid_argument` |
| the code means something where it lands: types, overloads, access, that a spelled name denotes its entity | **the destination**, by `slip verify` | the post-image must parse in every observer; each spelled piece has its obligation; each copy its carried-code obligation; **the destination's parse of the fragment has the shape the pattern parse had** (§9.2 rule 5) |

The honest limit: a fragment can be grammatical and wrong in every
place it lands (`${a} + ${b}` with two pointers), and nothing before
the destination can know, because the fills are values of a run and
the place has the subject's types. What the design guarantees is the
order of failure: shape at compile, grammar at load, meaning at
verify, and **never an applied edit that did not pass the last**.

**The pattern parse.** The host writes a small translation unit round
the fragment and parses it with Kiln's public `Parser` over an
in-memory file (virtual files exist at the pin; `parse_type_id` and
the statement entry are crate-private, so every host is a whole
translation unit, which needs no new Kiln surface). Holes become:
a `type` hole, a type parameter `T_i`; an `expression` hole, a
parameter of dependent type; `template` with `template_arguments`, a
template template parameter taking a pack, with a pack of type
parameters as arguments; a `member` hole, a member name of a dependent
object; `namespace`, a namespace declared in the host; `name`, a fresh
identifier; `statement(s)`, a call of a dependent function parameter.
The host is chosen by the fragment's template:

| Fragment | Host | Notes |
|---|---|---|
| `expression`, `statement` | the body of a function template | |
| `declaration` that parses as a block declaration, `declarator` | the body of a function template | `declarator` after a dependent type: `T_0 ‹text›;` |
| `declaration`, otherwise | a member of a class template; if that fails, namespace scope | at namespace scope nothing is a template, so `expression` and `type` holes directly in such a fragment are not supported in version 1: the fragment may hold `namespace`, `name`, `declaration(s)` holes. This is what `namespace ${ns:namespace} { ${m:declarations} }` and `using namespace ${ns:namespace};` need |
| `type` | the right of an alias template | |
| `specifier`, `attribute` | on a function declared in a class template | |

The first host that parses with no diagnostic is the fragment's; none,
and the load fails with the diagnostics of the first. **The shape** is
recorded: for each hole, the syntax and part of the node it became and
the chain of syntaxes from it to the fragment's root; for the root,
its syntax. Where the pattern parse and the destination could
disagree (a `T_i * x` that is a declaration in the pattern and a
product at the destination; `a < b > c`), the destination's tree is
compared with the shape in verify, and a difference is a finding. The
pattern parse is therefore never trusted about the destination; it is
a filter that rejects early and a statement of intent that is checked
late.

Finding the fragments at load: the host walks the transform's
translation unit for specialisations of the seven templates
(`TemplateTables::specs_of` lists them at the pin, and class-type
template arguments work there; revision 1's request KS7 is withdrawn)
and reads their text argument. A fragment first instantiated inside a
transform's own template, during a run, is parsed then, once, and an
ill-formed one fails the job, not a site.

## 6. Requalification

> **Superseded by [09](09-namespace-migration.md) §6 and §7;
> review 2's MF4 to MF9 and MF12 are fixed there.** Design 09 (the
> namespace migration, M4; merged) owns the single specification of requalification: R2(a)
> and R3 on a qualifier's first component, R5 on every namespace of
> the new chain and on inline children, R6a, R6b's built-in callee and
> its refinement for operators, the proof of `insert_using_directive`,
> and what `stays` must keep. This section is left as revision 2 had
> it, with only §6.2's paragraph on existing code brought up to
> WP-144. The rules below are known to be incomplete in the ways
> review 2 lists; nothing is to be implemented from them. The L2
> `relocate_namespace` of §10.1 is the equality test of 09's native
> one.

### 6.1 The decision

01 §9.2 wrote `cat(spell(parent_of(target)), "::")` because `spell`
could not be asked the real question: *what must be written here so
that this name denotes what it denoted, after the run's relocations?*
Version 1 makes `spell` answer that, and adds the bulk form and the
one edit that changes lookup for other names:

```cpp
consteval void requalify(std::span<const info> references, edit_options = {});
// for each reference r, in effect:
//   replace(extent_of(r), spell(referent_of(r)), options)
// with the differences of §6.3.
consteval guard insert_using_directive(position, info namespace_entity, edit_options = {});   // §6.4

consteval void expect_relocated(info ns, info new_parent, std::string_view new_identifier, declare_options = {});
consteval void expect_kept(info entity, std::string_view why, declare_options = {});
consteval info namespace_in(info parent_namespace, std::string_view identifier);
```

`expect_relocated` is the trusted base's namespace rule
(`spec/verify.md` §2.1): the owned members of `ns` are, after the run,
members of the namespace `new_identifier` of `new_parent`. `expect_kept`
is its `kept` list. `namespace_in` names a namespace by its parent and
identifier whether or not this unit declares it: the destination is
often one this unit has never seen, and after the run it must be
spelled.

**No exemption** (review 1, B1). A `requalify`, a `spell` and an
`identifier` edit change bytes and nothing else: the entity that holds
one must have the same digest before and after, under the declared
rules, exactly as in version 0. They are never an edit site in the
sense of §9.2. So the motivating case is proved by digest equality of
every entity in every unit, and by nothing weaker.

**The product path** (the coordinator's ruling on Q6). The namespace
migration ships as the native transform of milestone M4. The L2
`relocate_namespace` of §10.1 is its equality test (both must give the
same edit set on the corpus) and this API's acceptance test.

### 6.2 What `spell` does under a relocation

The spelling of entity `E` at a place is computed in **post-image
terms**. Each entity has a post-image name: its own, with every
relocated namespace on its path replaced, *unless the entity stays*.
Whether it stays is not known in map: it is the transform's guard
(`expect_kept(E, why, {.when = g})`), decided by the fold. The place
has a context, the innermost namespace-scope declaration around it,
which moves or stays by the same rule.

So a spelled piece under a relocation is not one text. It is a
**decision list**: pairs of (guard, text), resolved in reduce after
the guards are decided. For one reference there are at most four
entries from stays-or-moves (target, context), times the two answers
of "declared there" (R5) and of a directive's guard (§6.4) where they
apply; ADL adds the associated entities' guards to the conditions, not
to the count.

**What stays without being said.** By `spec/verify.md` §2.1 and
`spec/digest.md` §3.4 (the coordinator's Q5): an explicit or partial
specialisation of a dependency's template, written in owned code
inside the old root, is a dependency's entity. It is keyed by its
template, no rule matches a specialisation, and it cannot move. So
`is_dependency` is already true for it in the unit that sees it, and
a transform needs no `template_of` case; revision 1's was redundant.
**Owned code already in the destination** is settled by WP-144
(`spec/landed/digest/WP-144.md`), and the API takes it as it is:

```cpp
consteval void expect_existing(info entity_or_namespace, std::string_view why, declare_options = {});
```

- It feeds `Declared.existing` (program-wide entities, by key) or
  `Declared.existing_local` (entities local to a unit, by key and
  file: every declaration's file must be listed). Which list is the
  trusted base's `is_program_wide`, asked by the host, not chosen by
  the transform. A namespace may be listed whole.
- The post-image name of an entity is mapped only if it is
  **`owned && !existing`**. An existing entity is spelled as it is.
- A namespace **stays** if it is listed whole, holds an existing
  member, or holds a nested namespace that stays; its own view is
  `owned && !stays`, and moved members in a staying namespace are a
  view unit of their own.
- When either list is not empty and the trusted base's probe of a key
  aborts, the unit is indeterminate, never `verified`. An entity that
  one observer sees as existing and another as moved is not verified.
- `relocate_namespace` (§10.1) declares every owned entity it finds
  under the new root as existing, under the fold that says no
  dependency declares it.

The STOP that revision 2 gave package API-R1a for this case is resolved.

The rules, in order. `W` is the name as written, `E` its referent.

| | Rule |
|---|---|
| R1 | **Dependency files are never edited**, and a reference in one is skipped silently: it is not ours and, since rules rename owned entities only, what it denotes does not move. |
| R2 | **Keep `W` when it still denotes `E`.** `W` is kept when, in the valuation at hand, (a) every component of `W`'s qualifier names a namespace or class whose post-image name is its name now; or `W` is unqualified, was found in a scope that is still an enclosing scope of the context after the run, and R5 passes; or `W` is unqualified and **was found through a using-directive** nominating `N` (Kiln records which), `E` stays a member of what `N` names after the run, the directive itself is in a scope that still applies to the context, and R5 passes. A name found through a directive whose target moves out of `N` is not kept: R4. A kept reference under every valuation is no edit at all. |
| R3 | **Map the qualifier.** Otherwise, if `W` is qualified, the qualifier becomes the post-image spelling of **the scope `E` is a member of**, written with as many components as `W` had where that still denotes it, and in full otherwise; a leading `::` is kept if written and not added. `legacy::x::T` becomes `acme::x::T` when `T` moves. This is defined by the referent, not component by component, so it has an answer when a namespace is **split** (the component `legacy` names two post-image namespaces; `E` is in exactly one). A component that is a **namespace alias** is kept when the alias, after the run, still names the namespace on `E`'s post-image path (an alias declaration is itself a reference, requalified like any other, so its post-image target is known); otherwise the alias is replaced by the path. |
| R4 | **Qualify what the context left behind.** If `W` is unqualified, found by ordinary lookup in a namespace that will no longer enclose the context (the use moves to `acme`, the target stays in `legacy`; or the reverse), or R2's directive or R5 clause failed, `W` becomes the shortest qualified name that denotes `E` from the context after the run by version 0's spelling rule (`spec/api.md` §7.2: a sibling's name or the fully qualified one). |
| R5 | **The destination's names.** An unqualified `W` (an identifier, or an operator, R6b) whose context moves into a namespace `D` is kept only if `W`'s identifier is not in the **destination set** of any namespace on the new enclosing chain that was not on the old one. The destination set of `D`, pre-image, over **every observer**: the identifiers declared in `D`; in the inline namespaces of `D`, transitively; and in every namespace nominated by a using-directive that appears in `D` or in those, transitively (a directive in `D` makes its names visible to unqualified lookup from inside `D`). The host records the set per shard for each destination namespace of a declared relocation, reduce unions them, and the decision list has the entry "declared there". If the identifier is there, R4's spelling is used. This is the two-view case: `acme` already exists, a dependency declares `acme::Foo`, and an unqualified `Foo` that meant `legacy::Foo` would now find both. The set is of identifiers, not entities: it over-qualifies and never under-qualifies. |
| R6a | **ADL, named functions.** A reference found by argument-dependent lookup (`how_found` is `adl` or `both`) is kept when the callee's namespace and every associated namespace of the call (Kiln records the set, §18.7 of its `spec/ast.md`) move together or stay together, and R5 passes for the name in every associated namespace's destination. Otherwise it is qualified by R4, which turns ADL off for that call; the callee is fixed, and the verifier checks it is the same function. |
| R6b | **Operators and implicit lookups** (review 1, MF2): `a + b`, `a << b`, `a == b` and their rewritten forms; `begin` and `end` of a range-`for`; `get` of a structured binding; a literal operator; `operator co_await`. They have no written name, so no row in the reference table at the pin, and nothing to requalify: **they cannot be edited, only kept or refused**. Request KR12 (§15) gives each a table entry with its candidate namespaces and ADL set, and then the rule is R6a's condition, with "refuse" where R6a says "qualify". Until KR12, the interim is computed from the tree and is a sufficient condition: such a use is kept when its callee is a member function or a built-in; or the callee's namespace and the context move together or stay together **and** every class-type argument's namespaces do the same; and R5 passes for the operator's name. Anything else gets a `refuse` stance and a report at the expression. A transform that wants `ns::operator+(a, b)` writes that edit. |
| R7 | **Members, injected names, built-ins** (`how_found` is `member`, `injected`, `builtin`): kept; a qualified member name `a.legacy::B::f()` has its qualifier mapped by R3. |
| R8 | **Macros**: §4.6. A reference at tier 2 or beyond that needs an edit is refused and reported. One that needs none in every valuation is kept silently. |
| R9 | **Dependent names.** A name in a template pattern that has no single referent is spelled per the rule that WP-154 settles for the trusted base; until then a dependent name that needs an edit under some valuation is refused and reported. |

**An owned operator stays with its operands.** One consequence is for
the transform and not for `spell`: an owned `operator==` in `legacy`
whose parameter types all stay in `legacy` (they are a dependency's)
is found by ADL through those types only as long as it is in
`legacy`. If it moved, every use from outside the namespace would
stop finding it. `refactor::stays` (§10.1) therefore keeps a function
for which `is_operator` is true when none of its parameter types
inside the old root moves. The rule is L2; the verifier proves each
use either way.

**No lookup simulation.** R2 to R6 are sufficient conditions computed
from what Kiln recorded when it resolved the name (the scope it was
found in, the using-directive it came through, the ADL set), and from
the declared relocations. They do not re-run lookup in an imagined
post-image, and where they cannot be sure they qualify or refuse. The
proof is not the rules: every entity that holds a requalified
reference must have its pre-image digest (§6.1), and that digest has
every callee, every operator's function and every implicit lookup's
result in it, whether or not the reference table had a row. A rule
that is wrong produces a finding, not a wrong program that verified.
A lookup-at-a-point facility in Kiln would let R4 and R5 qualify
less; it is §17, not a need.

**Why primitive:** it needs the unit's lookup record, the run's
declared relocations and the reduce-time choice between variants. None
is visible to a transform. `requalify` beside `spell` is the cost
exception: one host call for all references (§13), with a conformance
case that it equals the loop.

### 6.3 `requalify` and the loop

`requalify(refs, o)` differs from the loop of `replace` in three ways,
all stated in §4.2: it does not throw per element; a reference that R2
keeps under every valuation makes no claim; a reference that cannot be
served gets a `refuse` stance and a report. With `o.when`, every
variant's guard, and every stance's, is conjoined with it. The R6b
check is part of `requalify(references_within(x))`: the host walks the
operator and implicit-lookup sites of the same nodes, since there is
no reference handle to pass.

### 6.4 `insert_using_directive`

```cpp
consteval guard insert_using_directive(position, info namespace_entity, edit_options = {});
```

A moved file that said `using namespace legacy;` and used names of a
dependency that stays in `legacy` and names that moved to `acme` wants
a second directive. That edit changes what **every** unqualified name
after it finds, so it is the one insertion a transform may not write
as a fragment (H4, and a `declaration` fragment that parses as a
using-directive is refused at the landing with `shadowing`).

1. The call records a **directive claim**: the position, the nominated
   namespace `N` (which may be prospective), the scope `S` the
   directive would appear in, and the extent of `S` after the
   position. It returns a guard `g`, an atom that reduce decides.
2. **`g` is true exactly when reduce can prove the directive captures
   nothing**: for every observer that sees the position, no
   unqualified identifier or operator token in `S` after the position
   (the expanded tokens, nested scopes included) is in the destination
   set of `N` (R5's set: `N`, its inline namespaces, the namespaces its
   own directives nominate, over every observer), **except** tokens
   that are references whose referent is, post-image, a member of that
   closure. Map records, per observer, the identifier set of the
   extent (a sorted vector of atoms; it is the same set for every
   directive at that position). Reduce intersects.
3. `g` false: no directive is inserted, in any observer, and nothing
   is refused. `spell` and `requalify` take `g` into their decision
   lists: under `g`, R2's directive clause may keep an unqualified
   name whose target is found through the new directive; under `!g`
   the same name is qualified by R4. So a file whose directive cannot
   be proved gets `acme::` on the uses that need it, which is always
   right and merely longer. **If inserting a directive cannot be
   proved, none is inserted** (the ruling on MF3).
4. `o.when` is conjoined; the edit takes part in groups like any
   other.
5. The existing `using namespace legacy;` is a reference to `legacy`
   and is requalified like one. When *nothing* that this unit declares
   stays in `legacy`, the old root may no longer be declared in that
   unit after the run and the directive would not compile. The
   host cannot decide that in map (another header may declare a kept
   member); the post-image parse finds it, per observer. A transform
   removes the directive under the guard it knows (§10.1 does not;
   it is a stated limit there).
6. What is not covered: names found only by ADL after the directive
   (a directive does not affect ADL); a name in a template that is
   looked up only at instantiation (dependent names are in the
   identifier set by their tokens, so they count: the test
   over-refuses). The proof remains the unit digests.

**Why primitive:** the proof needs every observer's tokens after the
position and the union of the destination's names, and the answer
feeds the decision lists of other edits in the same reduce.

### 6.5 The motivating case, point by point

| Requirement of the brief | How it is met |
|---|---|
| dependencies keep using the old root | R1; and `expect_relocated` moves owned entities only, as the trusted base's rule does |
| the new root is already used by dependencies | `namespace_in` names it; R5 handles its names, its inline namespaces and its directives; blocks of the new name already exist and the rename of an owned block joins them |
| some dependencies never migrate | their entities stay; R4 qualifies uses of them from moved code (`legacy::Dep`) |
| two-view namespaces | a `legacy` block in owned code holding a declaration of a dependency's entity (a forward declaration, a specialisation of its template) is split in place by `reopen` (§4.9): the member stays under the old name, at its place. Which members stay is a fold, so the reopen is guarded |
| every use resolves as before, ADL included | R6a and R6b for the edit; **digest equality of every entity** for the proof (§6.1) |

### 6.6 What a migration refuses, and how often

Review 1 found that revision 1's library would have refused almost
everywhere on LLVM (a nested namespace, an `#ifndef NDEBUG` in a
member). Those causes are gone (§4.9, §10.1). What is left to drive
the refusal rate, per site and never per run:

| Cause | Refused when | Expected weight on LLVM |
|---|---|---|
| a reference at tier 2 or 3 that needs an edit | always in version 1 | the largest: [04](04-macros-and-configurations.md) measured the tiers; references that need *no* edit are kept silently, and inside one root most do not |
| an operator or implicit lookup that fails R6b's interim condition | until KR12 | small inside one root (operands and operator move together); real where an owned operator takes a dependency's types, which `stays` handles |
| a dependent name that needs an edit | until WP-154 | proportional to qualified dependent names that mention the old root |
| `list_differs`, or a namespace member cut by a directive | a member list seen differently by two configurations | rare: it needs an `#if` that changes which members a *namespace block that also needs a split* has |
| the namespace's braces or name come from a macro | always | per macro, not per use; libc++ opens `std` with `_LIBCPP_BEGIN_NAMESPACE_STD`, which is the known case: a reported site for a person |

A directive that cannot be proved is not in the table: it costs
qualification, not a refusal. The numbers are M4's to measure; what
this section promises is that no refusal is caused by the *shape* of
ordinary code (nesting, conditional members, order), only by a macro,
an unlanded request, or a real disagreement between configurations.
## 7. Values, folds, accesses

### 7.1 Values

```cpp
class value;                                    // null: not a constant
consteval value constant(bool);  consteval value constant(long long);  consteval value constant(std::string_view);
consteval bool operator==(value, value);
consteval bool is_boolean(value);  consteval bool as_boolean(value);
consteval bool is_integer(value);  consteval long long as_integer(value);
consteval bool is_string(value);   consteval std::string as_string(value);
```

A `value` is a host-side handle to a constant of the subject: the
transform never holds a subject object, only asks. Version 1 answers
for `bool`, integers and enumerations (as integers with their type
kept), and character arrays and string literals (as strings). Other
constants exist (`value` is not null, `==` works, `literal(v)` throws
`unsupported`). An integer that does not fit `long long` answers
`is_integer` and throws `limit_exceeded` from `as_integer`.

**Why host-side:** the subject's `int` is not the transform's `int`
(two universes, two targets), and `literal(v)` must print the value
with the subject's type and suffix.

### 7.2 `constant_value_of` and assumptions

```cpp
class assumptions;                                           // a value; the default is none
consteval assumptions assume(assumptions, info expression, value);
consteval value constant_value_of(info expression, assumptions = {});
consteval bool  may_have_side_effects(info expression, assumptions = {});
```

1. `constant_value_of(e)` is the value `e` **would have when evaluated
   at run time**, if the subject's rules fix one, or null. The subject's
   evaluator is used (Kiln's Oven on the subject's own unit), but the
   evaluation is **not manifestly constant-evaluated**:
   `std::is_constant_evaluated()` is `false`, `if consteval` takes its
   `else`, and a call of an immediate function is evaluated as the
   constant it is. Review 1 (B2): folding `is_constant_evaluated() ||
   slow()` to `true` and dropping `slow()` removes the only branch
   that runs. The initialiser of a `constexpr` variable *is* manifestly
   constant-evaluated and is evaluated so when the fold reads the
   variable; the mode belongs to the expression's own context, never
   to the fact that a transform asked.
2. **An assumption is about a site**: "this expression node has this
   value". `assume(a, e, v)` returns `a` with that added.
   `constant_value_of(e, a)` evaluates `e` with each assumed node
   inside it taken as its value, **without evaluating it**. An
   assumption is never about "every call of `f` in the unit": the
   transform finds the sites and assumes each (rule 3), which is what
   keeps `fast_ && other.isOn()` from being folded by an assumption
   meant for another object's call (§10.2).
3. **Why sites and not predicates.** 07 wrote
   `assuming(call_to(Switch::isOn, flag), true)`: a predicate over
   calls. A predicate needs a language (which calls, on which objects,
   with which arguments), and the host would own it. Sites need none:
   the transform finds the calls with the queries it already has
   (`calls_to`, the tree, `constant_value_of` of the constructor's
   argument) and assumes each. Every pattern a predicate language could
   express is a loop in L3, and so is every one it could not.
4. `may_have_side_effects(e, a)` is false only if **nothing in Kiln's
   full tree under `e`**, implicit nodes included and assumed nodes
   excluded, is one of: a call, of any function, by any syntax (a
   named call, an overloaded operator, a conversion function, a
   constructor, an implicit constructor or conversion in an implicit
   node); the destruction of a temporary whose destructor is not
   trivial; an assignment, an increment or decrement; `new`, `delete`,
   `throw`; a read of a volatile object; a statement expression or
   anything the host does not classify. **Every call is a possible
   side effect** (review 1, MF1: revision 1 let a `constexpr` function
   with a visible body through, and it could write through a pointer
   argument). Sub-expressions that the fold shows unevaluated under `a`
   (the right of `true || f()`, by rule 1's semantics and for built-in
   operators only) do not count. KS8 can later prove particular
   callees pure; until then this is less capable than it could be and
   not wrong.
5. **An assumed node absorbs its subtree.** `flag.isOn()` assumed
   `true` is not evaluated, so neither is anything under it. If the
   subtree is `registry().lookup("x").isOn()`, the calls of `registry`
   and `lookup` are dropped with it and no check saw them. That is what
   the transform asked for; the run output lists, for every root
   assumption, the calls inside the assumed node (§9.3 rule 4), so a
   person reviewing "this flag is on" sees what goes with it.
6. `assume` throws `wrong_kind` for a non-expression, and
   `invalid_argument` if the value's type is not the expression's after
   conversion to a prvalue. Assuming two values for one node is
   `invalid_argument`.
7. **Answers do not depend on call order** (review 1, MF11). The
   evaluator can instantiate templates and define implicit members
   while it folds. The host therefore runs each transform against a
   snapshot: before the first query of a run on a unit, the tables a
   query can read (entities, references, templates' specialisation
   lists, the tree) are frozen at their state after the parse;
   anything an evaluation adds goes to an overlay that the evaluator
   sees and **no query lists**. `members_of`, `references_to`,
   `variables_of` and the digests are the same before and after any
   number of folds. KS5 (§15) asks Kiln for the contract that makes
   the overlay cheap; without it the host copies the affected tables.

**The residual is L2.** 07 asked for "the expression that remains".
There is no such primitive: `<slip/fold.h>` (§10.2) walks the
expression with `constant_value_of`, `operator_of`, `callee_of` and
`child_of`, and replaces a node by a copy of the operand that remains
or by `literal(v)`. It assembles nothing: what remains is a copy of
what was written. The host memoises `constant_value_of` per (node,
assumption set), computed bottom-up, so the library's top-down walk
costs one evaluation per node (in revision 1 it was quadratic in
depth). A primitive
`residual_of` was rejected because *which* simplifications are wanted
is policy (drop `true &&`, or also fold `x == x`? keep a decided
`while (true)`?), and policy that lives in the host can only be
changed by a release.

### 7.3 Justifications: the fold claim as an effect

Revision 1 let the host infer, from the queries a transform had made,
why an edit was allowed to drop code. Review 1 asked for the claim to
be an explicit effect. It is a value the transform makes and attaches:

```cpp
class justification;
consteval justification because_neutral(info dropped_operand, assumptions);
consteval justification because_decided(info condition, assumptions);
consteval justification because_constant(info replaced, assumptions);
consteval justification because_same_value(info replaced, assumptions);
// in edit_options:  justification because = {};
```

| Claim | Says | The edit it may be attached to |
|---|---|---|
| `because_neutral(x, a)` | `x` is an operand of a **built-in** `&&` or `\|\|` (`callee_of` the operator expression is null); under `a` its value is the operator's neutral value (`true` for `&&`, `false` for `\|\|`); and evaluating it has no side effect | a `replace` of the operator expression whose code carries the other operand by one `copy` |
| `because_decided(c, a)` | `c` is the condition of an `if` that has no init-statement and declares nothing in its condition, or of a conditional expression, with either value; or of a `while`, or of a `for` with no init-statement, **with the value `false` only** (review 2, blocker 2: a `while` decided `true` replaced by its body is a loop turned into one pass); or of a `do`/`while`, with the value `false` only, whose body holds no `break` or `continue` that binds to it (the body runs once, and the part taken is the body); under `a` it has that value; evaluating it has no side effect; and the part not taken holds no label that can be reached from outside it (a named label, or a `case` of an enclosing `switch`), and no `co_await`, `co_yield` or `co_return` (dropping the last one changes what kind of function this is). So the part not taken is never evaluated | a `replace` of the statement or conditional expression whose code carries the part taken by one `copy` (of the branch, or of its statements); when no part is taken, `remove` of the statement or its replacement by a null statement |
| `because_constant(e, a)` | under `a`, `e` has a value and evaluating it has no side effect | `replace(e, literal(v))` |
| `because_same_value(e, a)` | all of: (1) `e` and the landed expression have the **same cv-unqualified type after the lvalue-to-rvalue conversion**, and it is a **scalar type that is not a pointer** (arithmetic, enumeration, `bool`, `nullptr_t`; no pointer, no pointer to member, no array, no class); (2) both evaluate under `a`, with no side effect, to values of **equal value representation**: the object representation without its padding bits (`-0.0` and `0.0` differ; so do two NaNs with different payloads; the padding of `long double` and the unspecified bytes of `nullptr_t` are not compared); (3) the landed expression is **usable in constant expressions**: a `constexpr` variable, an enumerator, or a `const` variable of integral or enumeration type with a constant initialiser; (4) the place takes a prvalue (§4.3: the conversion is applied to whatever stands there) | `replace(e, spell(constant))`: `42` becomes `kAnswer` |

1. In every shape the claim justifies the **dropped extents** and
   nothing else: whatever the edit writes round the copy (a cast) is
   new code and is listed as such (§9.2). `false && f()` is not a
   `decided` claim: the whole expression is `because_constant`, and
   `f()` does not count as a side effect because it is not evaluated.
   Making a justification has no effect and no check but handle
   kinds. Attaching it does: the verb checks that the edit has one of
   the claim's shapes (`invalid_argument`: a transform bug), and runs
   the host's fold; if the fold does not give the claimed value, or
   the side-effect check fails, the verb throws `refused` with
   `unproven`.
2. The claim travels with the edit to the plan: (kind, the node's
   place, the assumptions as (site place, value) pairs). **The trusted
   base derives the rest from the pre-image tree**: which operator,
   whether it is built-in, the neutral value, which branch, what
   becomes unevaluated (§9.3). It takes none of that from the host.
3. An edit with no `.because` that drops code is still made. Its drop
   is listed in the verdict as unjustified (§9.3 rule 5), which is the
   right outcome for "delete this logging statement".
4. **Why `because_same_value` is this narrow** (review 3, blocker 2).
   "Equal" by `==` passes `0.0` replaced by a `-0.0` constant, and
   `1/x` changes sign. A glvalue compared by content passes `"abc"`
   replaced by `kName`, and the object's identity changes. A `const
   int` initialised by a call is "the same value" in an evaluator and
   a read of zero during dynamic initialisation in the program
   (`int n = kAnswer;` joins the ordering race that `int n = 42;` was
   not in). Hence scalar non-pointer, representation, and usable in
   constant expressions. Revision 3 also offered "a copy of another
   constant expression"; that is withdrawn: such a copy is never in
   place (§9.2 rule 5a), so it could never be a justified shape.
5. **Why there is no kind for "a literal replaced by a name of
   another type"** (review 2's `true` to `Fill::yes`): the two values
   are equal only through a mapping the transform invented, and the
   edit is right only together with the changed parameter type and
   what the function's body does with it. That is a declared change
   that verification bounds, not a drop an evaluation can justify; the
   literal is listed. A kind that accepted it would have the trusted
   base trusting the transform's table.
6. `fold::simplify` (§10.2) is thirty lines over these. Form 3 of 07
   ("the initialiser is `true` under the flag's assumption, whatever
   its shape"; "`fast_ && n_ > 0` becomes `n_ > 0`") is
   `constant_value_of(init, a)` and a `because_neutral` per dropped
   read.

**Why primitive:** it is the effect channel to the trusted base. The
alternative, a protocol read off the query history, made the proof
depend on what else the transform happened to ask.

### 7.4 `access_of`

```cpp
enum class access : unsigned {      // open
  none = 0, read, write, read_write, address, bind, bind_const, object_of_call,
  object_of_member, capture_by_reference, capture_by_copy, discarded, unevaluated, other,
};
consteval access access_of(info expression);
```

What the immediate context does with the object the expression names:

| Value | The context |
|---|---|
| `read` | the lvalue-to-rvalue conversion is applied (a value is taken) |
| `write` | the left of `=`, or the object initialised |
| `read_write` | a compound assignment, `++`, `--` |
| `address` | the operand of unary `&`, or an array decaying to a pointer |
| `bind`, `bind_const` | bound to a reference (an argument, an initialiser, a return) |
| `object_of_call` | the object of a member function call; `callee_of` the call says which, and whether it is `const` |
| `object_of_member` | the object of a member access that is not a call; ask again of the parent |
| `capture_by_reference`, `capture_by_copy` | named in a lambda capture, or used inside a lambda that captures it by default |
| `discarded` | a discarded-value expression |
| `unevaluated` | inside `sizeof`, `decltype`, `noexcept`, `typeid` of a non-polymorphic type |
| `other` | none of the above was recognised |

One step, not a dataflow: where a reference goes after it is bound is
the transform's to follow or to refuse. **`other` is an escape**: the
classification is closed over what the host recognises, and anything
else must be read as the worst case. In a template pattern, a use whose
conversion depends on a template parameter is `other`.

**Why primitive:** the conversions that decide the answer are implicit
nodes, which the written tree does not have (§3.1 rule 1).

### 7.5 What Kiln must provide

"Pin" is Kiln at Slip's pin `040bc36bf`. Requests are drafted in §15.

| Query | Status | What it rests on |
|---|---|---|
| Statement tree: syntax, parts, children | **kept at the pin** | the statement nodes and their child links. The parent map is the host's: Kiln's `spec/ast.md` promises a `ParentMap` and the crate has none, so the host builds it in one walk (reported to Kiln as a spec defect, not a request) |
| Statement extents | **request KR10**; interim at the pin | a statement has a start location only. Interim: the extent from the first and last expanded tokens of its children plus the `;` that follows, exact or null. KR10 makes it exact for all |
| `else`, `=` of optional parts | **kept at the pin** | found from neighbouring tokens (§4.5 rule 7) |
| Expression tree and extents | **kept at the pin** | the written extents of Kiln's `spec/ast.md` §21 (KE1) are recorded for every expression (not opt-in), exact or none, and `ParenExpr` is kept as a node, so `parenthesized` is real |
| Declarations, declarators, enumerators, parameters, init-captures | **kept at the pin** | declaration extents (§19 there) |
| Clauses: mem-initialisers, base-specifiers, template arguments, simple captures, attributes; the `:` introducers | **request KR11**; interim for mem-initialisers | the nodes exist (a constructor's initialisers with a written index and a location); their ranges do not. Interim: a mem-initialiser's extent from its target's name token to the **closing bracket that matches the bracket after the name**, found by a balanced scan of the expanded tokens, exact or null (revision 1 stopped at the initialiser's last token, before the `)`) |
| Written types: specifiers, type-ids, abstract declarators | **request KR13**; interim for named type specifiers | a named type's reference row gives its name and template-argument extent. Nothing gives `const`, `*`, `&`, `decltype(…)`, a trailing return type |
| Constructions | **kept at the pin** | the four construction nodes, a variable's initialiser and its style, a constructor's initialisers |
| `how_found`, ADL sets, using-directive provenance, for written names | **kept at the pin** | the written-reference table (§18 there), all stages landed |
| The same for operators and implicit lookups | **request KR12**; interim from the tree | no table row exists for `a + b`, range-`for`'s `begin`/`end`, structured bindings' `get`. Interim: R6b's sufficient condition, from the resolved callee and the argument types |
| `callee_of` an operator expression; `is_operator` | **kept at the pin** | the resolved function of an overloaded operator node |
| `type_entity_of`, `variables_of`, `template_of`, `is_constructor`, `is_data_member` | **kept at the pin** | the type and declaration tables |
| `constant_value_of(e)` | **request KS5**; interim at the pin | `eval_const` is public and needs the semantic state that built the unit, but the pin's fold is manifestly constant-evaluated and cannot be told otherwise. Interim: the plain fold, used only where the host can show the mode makes no difference (no call in the expression, or only calls whose bodies hold no `is_constant_evaluated` and no `if consteval`, transitively over visible bodies); null elsewhere. KS5 asks for retention after the unit is finished, for the non-manifest mode, and for the overlay of rule 7 |
| `constant_value_of(e, a)` | **request KS6**; interim at the pin | no override hook exists. Interim, in the host: a structural fold over `!`, built-in `&&`, `\|\|`, `?:`, `==`, `!=`, parentheses and conversions to `bool`, with assumed nodes as leaves and the plain fold on subtrees that hold no assumed node; null beyond that. It is exact where it answers. KS6 gives the general fold |
| `may_have_side_effects` | **host, at the pin**; **request KS8** to say less often `true` | a walk of Kiln's full tree by rule 4. The implicit nodes it needs (conversions, temporaries, their destructors) are in the tree at the pin |
| `access_of` | **kept at the pin** | the implicit-cast chain above the node, the parent map, lambda capture records |
| Destructor triviality (H2) | **kept at the pin**, to confirm in package API-E3 | class data |
| The expanded tokens of a range (H1, §6.4) | **kept at the pin** | the token stream and expansion records already used by version 0's ranges |
| Parsing a fragment as a translation unit | **kept at the pin** | the public `Parser` over a preprocessor; virtual files in the source manager |
| The specialisations of a template in the transform unit | **kept at the pin** | `TemplateTables::specs_of`; KS7 withdrawn |
| Lookup at a point | **not at the pin, not requested for version 1** | §17 |

Nothing in this table is "not possible". Where a request has not
landed the interim is either null, `true`, or a refusal: less capable
and never unsound (the coordinator's ruling on Q11).

## 8. Facts, guards and groups across translation units

### 8.1 Facts

```cpp
struct all_of;  struct any_of;  struct sum;  struct key_set;      // the folds
template <class Fold> struct fact {
  constexpr explicit fact(std::string_view name);
  consteval fact_key<Fold> operator[](info entity) const;         // keyed by the entity's key
  consteval fact_key<Fold> operator[](entity_key) const;
  consteval fact_key<Fold> operator()() const;                    // one key for the whole run
};
constexpr slip::fact<slip::all_of> names_flag{"flag.names_flag"};

consteval void contribute(fact_key<all_of>, bool);    consteval void contribute(fact_key<any_of>, bool);
consteval void contribute(fact_key<all_of>, guard);   consteval void contribute(fact_key<any_of>, guard);
consteval void contribute(fact_key<sum>, long long, info at);
consteval void contribute(fact_key<key_set>, info entity);
```

1. A fact is declared as a `constexpr` object: a name and a fold. Its
   identity is **(the transform, the name)**: the same fact in every
   translation unit that transform is evaluated on, and a different
   fact from another transform's of the same name. Two transforms of
   one run that include one library header each get their own copy of
   its facts, which is right: each runs the library's code for itself
   (review 1: a run-wide name let one transform's `blocked` block
   another's). Sharing a fact between transforms on purpose is not in
   version 1 (§17). Two declarations of one name with different folds
   in one transform fail the run when it is planned.
2. A key is (fact, entity key) or (fact, the run). The entity key is
   the one the trusted base uses (`spec/api.md` §2.2): the same in
   every unit that sees the entity. That is the join.
3. **The folds are the host's**: `all_of` and `any_of` over booleans,
   `sum` over integers, `key_set` (a set union of entity keys). Each is
   commutative, associative and, but for `sum`, idempotent, so a
   contribution made by forty observers that all include one header
   counts once and the order never matters.
4. **`sum` needs a site.** `contribute(k, n, at)` is identified by
   (key, the site's place, value) and counted once however many
   observers make it. Without the site a sum would count a header's
   contribution once per includer, and the answer would depend on the
   build graph. Rejected: user-defined folds in version 1 (the fold
   would run in reduce, in the evaluator, per key; `min` and `max` are
   the next host folds if use asks).
5. `contribute` is write-only. Nothing in map reads a fact of the same
   round: no `get_fact` (01 §11, 07 §4).

### 8.2 Guards and the "at least one contribution" rule

```cpp
class guard;                                    // the default is "always"
consteval guard operator&&(guard, guard);  consteval guard operator||(guard, guard);  consteval guard operator!(guard);
consteval guard always();  consteval guard never();
consteval guard holds(fact_key<all_of>);   consteval guard holds(fact_key<any_of>);
template <class F> consteval guard contributed(fact_key<F>);
consteval guard examined_everywhere();
consteval guard examined(info entity);
```

1. A guard is an opaque value. A transform builds it and cannot test
   it: there is no conversion to `bool`. In the host it is a node of a
   hash-consed DAG in **canonical form**: constants folded; `!!g` is
   `g`; `&&` and `||` flattened to n-ary nodes whose operands are
   sorted by a key that depends only on content (atoms by (kind, fact
   identity, entity key), compound nodes by their operands' keys) and
   deduplicated. Negation is not pushed inward and nothing is
   distributed (no normal form that can grow). So `a && b` and
   `b && a` built in two observers are one guard and their claims
   collapse; guards that are equal as functions but built differently
   (`a && (b || c)` against `(a && b) || (a && c)`) are different
   nodes, which costs a missed collapse of two *equal* edits under two
   guards and gives the OR of §8.4, the same result.
2. **`holds(k)` is true exactly when `k` has at least one contribution
   and its fold is true.** For `any_of` that is the fold. For `all_of`
   it is the rule 07 §4 asked for: `all_of` over nothing is *not* true.
   A class with no constructor definition in any unit does not "have
   every constructor naming the flag".
3. So `!holds(k)` is true when nobody contributed. A transform that
   means "contributed, and false" writes `contributed(k) && !holds(k)`.
   Both are needed: "nobody objected" (`!holds(blocked[m])`) wants the
   first reading and is the common one.
4. **`examined(e)`** is true when every observer **that includes a
   file declaring `e`** ran the transform to its end. An observer that
   failed to parse, hit a budget or threw is a unit that may hold a use
   nobody saw (07 §2.2); a guard that says "nobody objected" is only as
   good as this atom, so a closed-world edit conjoins it. The scope is
   what makes it usable: revision 1 had only `examined_everywhere()`,
   and one unit that fails to parse anywhere in LLVM would have
   disabled every closed-world edit of the run. The include record is
   the plan's, and it is used only for an observer whose
   **preprocessing completed**: a unit whose preprocessing did not
   complete (a missing header, a failed `#error`, a budget) counts as
   including **every file**, whatever an earlier run recorded for it
   (review 2, MF11: without this, round 1 of §10.2 is not closed under
   failed units). An entity with no declaration in a
   file (a prospective one, a built-in) gives `examined_everywhere()`,
   which stays for transforms that mean it. Both are host atoms
   because only the driver knows the plan.

### 8.3 Guard-valued contributions: a fixed point with one parse

`contribute(k, g)` contributes not a boolean but a guard: "`k` is true
for me if `g`". The facts then form a system of boolean equations
over all keys, which reduce solves:

1. Build the dependency graph: `k` depends on every key under `holds`
   or `contributed` in a guard contributed to it, with a sign (under an
   odd number of `!` it is negative).
2. Take its strongly connected components in dependency order. A
   component with a negative edge inside it is an error of the run
   (`cyclic-facts`, the keys named), and nothing is applied: "true if
   not itself" has no meaning to choose.
3. A component must be all `any_of` or all `all_of` (a mixed one is the
   same error). `any_of` components take the **least** solution (start
   false; a key is true when some contribution's guard is). `all_of`
   components take the **greatest** (start true for keys with a
   contribution; a key turns false when some contribution's guard is
   false).
4. The solution is unique, independent of the order of observers and
   shards, and costs time linear in the number of distinct
   contributions.

This is what makes "propagate to a fixed point" a one-parse transform:
"`f` may be `noexcept` if every function it calls may" is
`contribute(may[f], holds(may[g]))` per call, an `all_of` fact, a
cycle of mutually recursive functions resolved coinductively, and the
edit `insert(…, {.when = holds(may[f])})` written in the same map
(§11.3). No round, no `reduce` entry. Rejected: leaving this to the
`reduce` entry (a script solving a graph problem in the constant
evaluator, single-threaded, over every key of the run).

### 8.4 Guarded edits, and many observers of one header

Every verb takes `.when`. Reduce, after the facts are solved:

1. evaluates each claim's guard; a claim whose guard is false **was
   never made**. It is not a `keep`, not a refusal, not a finding.
   The same holds for a stance (`keep`, `refuse`), a declared change
   and a justification's assumptions: under a false guard none
   exists;
2. resolves each spelled decision list (§6.2) to one text;
3. then does what `spec/edits.md` §5 says, unchanged: collapse by
   site, stances, groups, list lowering (§4.5), overlap, carried edits.

**Shared headers** ([02](02-pipeline.md) §4). Forty observers include
`widget.h` and each emits "remove the member `fast_path_`" under the
same guard. Their claims have equal places and equal content; the
guard is equal by hash-consing; they collapse to one, as version 0's
equal edits do. Ownership of the header's shard decides who *writes*
the edit, as today. Nothing here adds an order.

**When the guards differ.** Observer A claims edit `E` at a site under
`g1`, observer B the same edit under `g2`. The claim is made if
`g1 || g2`: B's false guard is B not claiming, and in version 0 an
observer that does not claim a site does not vote. This is D11,
confirmed by the coordinator (Q7) with three conditions, all met
here: **a false guard leaves no stance** (rule 1: B's false guard is
not a `keep`, and B cannot be read as objecting); **stances can be
guarded** (an observer that does object says
`keep(n, why, {.when = !g2})` or contributes to a fact); and
**verification is never weakened by it**: B verifies the post-image
it sees whatever its guard said, so an edit that A's guard let
through and that breaks B's view is a finding in B.
**A transform that needs "only if every observer agrees" must say it
with a fact**, as §10.2 does: `contribute(blocked[m], true)` from the
observer that objects, `!holds(blocked[m])` in everyone's guard. The
difference is deliberate: a guard is one unit's condition for its own
claim; a fact is the cross-unit statement. Different *edits* at one
site under guards that are both true are `divergent`, as today.

### 8.5 Groups that span translation units

```cpp
consteval group group_of(info entity, std::string_view tag = {});
consteval void require(group, guard);
```

`group_of(e, tag)` is the group named by (the transform, the entity's
key, the tag): the same group in every observer that asks. Its edits
come from different evaluations and apply together or not at all
(`spec/edits.md` §4.7's rule, with the union taken across shards by
name). `require(g, guard)` adds a condition to the whole group without
an edit. `new_group()` remains the anonymous, per-evaluation group.

A group fails as a whole when any member claim is rejected by reduce
(`with_group`). A member whose *guard is false* was never made (§8.4
rule 1) and does not fail the group: that is how "this observer's
alternative" works. Edits that must stand or fall with a guard put the
guard on each, or once with `require`.

### 8.6 The `reduce` entry and rounds

```cpp
consteval void reduce();            // optional entry point, global namespace; once per round, after the fold
// in reduce():
consteval bool folded(fact_key<all_of>);   consteval bool folded(fact_key<any_of>);
consteval long long folded(fact_key<sum>); consteval std::size_t folded_size(fact_key<key_set>);
// in transform() and reduce():
consteval unsigned round();                               // 0, 1, …
consteval void request_round(std::string_view why);
// in transform(), round 1 and later:
consteval bool prior(fact_key<all_of>);  consteval bool prior(fact_key<any_of>);
consteval std::vector<info> prior(fact_key<key_set>);     // the members of the set that this unit sees
```

`prior(key_set)` answers with **this unit's entities**, not with keys,
**in ascending order of entity key** (the key's bytes: the same order
in every observer and every run, and nothing to do with handles):
the host intersects the folded set with the unit's key index (a hash
probe per member that the shard's bloom filter of keys lets through),
so a set of a hundred thousand candidates costs a unit only for the
few it declares. Revision 1 returned every key to every unit and had
the transform call `find` on each: `O(candidates × units)` evaluator
steps. `prior_keys`, `find` and `keys_of` are gone.

The three ways for a decision to cross units, cheapest first, and when
each is warranted:

| | Mechanism | Use it when | Cost |
|---|---|---|---|
| 1 | **Guarded alternatives**: every observer writes its edit under a guard; a fact decides | the *site* of every edit is known to the observer that owns it; only *whether* is unknown | one map |
| 2 | **Guard-valued contributions** (§8.3) | *whether* depends on other facts, transitively, cycles included | one map; reduce linear in contributions |
| 3 | **A round**: `request_round`; the next map reads the folded facts of the one before | *what or where to edit* is discovered in another unit: an observer cannot know a site is one until some other observer has said so, and writing a guarded edit at every possible site is too many edits | one more map over every observer |

The `reduce` entry is evaluated once per round with the folded facts
readable. It may report and `request_round`. It makes no edits: an
edit needs a subject unit, and reduce has none. (A file made once for
the whole run is made in map, by every observer, and collapses:
§11.1.)

Rules of rounds:

1. **The pre-image is the same in every round.** No edit is applied
   between rounds; a round is map again, on the same bytes, with one
   more input. So `prior` facts are facts about the sources, and stay
   true.
2. **Only the last round's effects count**: edits, contributions for
   guards, reports and declared changes of earlier rounds are dropped,
   except the folded facts, which the next round reads as `prior`.
3. A round is the last if nothing in it, map or reduce, called
   `request_round`. A run has a limit (`--max-rounds`, default 3);
   reaching it with a request pending fails the run with
   `not-converged`, and nothing is applied.
4. `prior` is a host call, so it is in the evaluation's trace: a
   memoised evaluation (§13.3) is reused in round `n` only if the
   prior answers it got are unchanged.
5. **Determinism.** Each round is a pure function of (sources,
   transform, options, the folded facts of the round before). The fold
   is order-independent. So the whole run is, for any number of
   workers and any shard layout.
6. In round 0, `prior` is false, or empty.

Form 3 of 07 is the case for a round, and §10.2 uses one, in the
shape review 1 (B3) requires: **round 0 collects candidates** (members
that some constructor initialises from the flag) in a `key_set`;
**round 1 has every unit that sees a candidate's class contribute**,
for each constructor it defines, what that constructor does to the
member, and write its edits as two guarded alternatives (the member is
always true; always false) so that no third round is needed. Its
`reduce` requests the round only if round 0 found a candidate, so a
run with no form 3 costs one map.

### 8.7 Declared changes carry guards; prospective entities

```cpp
struct declare_options { guard when = {}; };    // extensible
consteval void expect_changed(info node, std::string_view why, declare_options);
consteval void expect_removed(info entity, std::string_view why, declare_options = {});
consteval void expect_created(info prospective_entity, std::string_view why, declare_options = {});
consteval void expect_layout_changed(info class_entity, std::string_view why, declare_options = {});
consteval void expect_assumed(assumptions roots, std::string_view why, declare_options = {});     // §9.3
consteval void expect_constant(info variable, value, std::string_view why, declare_options = {}); // §9.3
consteval void expect_existing(info entity_or_namespace, std::string_view why, declare_options = {}); // §6.2
consteval info prospective(info scope, std::string_view identifier);
consteval code declare(info prospective_entity);
```

A declaration under a false guard was not made, as an edit. So "the
member is removed" is declared by every observer under the guard of the
removal, and exists exactly when the removal does. `expect_changed`
accepts any node in version 1 (version 0: a reference or an
expression), and it is the **only** way to waive an obligation: it is
a structured entry of `Declared` naming the node, shown in the
report. An edit's `note` is text for a person and waives nothing
(review 1, MF6: revision 1 let a note excuse a type change).

**A prospective entity** is one the run creates. `prospective(scope,
id)` gives its handle, the same in every observer and every edit that
asks with the same scope and identifier:

| `scope` is | The entity is | Its key |
|---|---|---|
| a namespace or class entity | a member the run will declare | the scope's key and the identifier, as the trusted base keys a declared entity |
| **a prospective entity** (a class, an enumeration or a namespace the run creates) | a member of it: an enumerator of a created `enum class`, a member of a created class | the same, from the prospective scope's key. Its `declare` must land inside the code that declares the scope, or in an edit tied to it |
| a statement that introduces a scope (a compound, a function body, a `for`, an `if` or `switch` with an init-statement) | a local of that scope | the place of the scope and the identifier; local to the unit |

1. `declare(e)` is its declaring name, for a `name` hole. One edit, in
   one place per observer view, must land it (two different landings
   are `divergent`; none, with a `spell(e)` applied, is a finding of
   reduce: "spelled and never declared").
2. `spell(e)` is a use. Edits that spell `e` and the edit that
   declares it are tied: if the declaring claim is rejected or its
   guard is false, every claim that spells `e` is dropped with it, as
   one group. That is what lets a *second* edit name what a first one
   made (review 1's hoisting case), and lets a transform make the
   helper in one unit and call it from forty (§11.1).
3. `expect_created(e, why)` declares it to the verifier:
   `Declared.created` has the key, and the entity found at the landing
   in the post-image must be the only new entity of that key. The
   spelled obligation at each use is version 0's, against that entity.
4. For a local, H1 (§4.4) is checked at the landing of `declare(e)`,
   and the alignment of §9.2 proves that no other name in the function
   changed its meaning.

## 9. Verification of transforms that change behaviour

This section proposes changes to `spec/verify.md`. It does not make
them. Every package that implements one is marked **trusted base** in
§16. It was rewritten after review 1, whose three blockers were all
here: each ended in a wrong verdict.

### 9.1 The decision

07 §5 offered two answers. **Both, staged.**

- **Stage 1: an exemption is an edit site, and only that.** A
  structural edit makes a *hole* where it landed. Everything that is
  not in a hole is compared, node for node, with the pre-image, and
  must be equal. Inside a hole, what was copied must mean what it
  meant, and what was dropped or newly written is listed for review.
  No edit ever exempts an entity as a whole. (Version 0's
  `expect_changed(entity)` still does what `spec/verify.md` §2.2 says:
  it is a person-visible declaration, not something an edit implies.)
- **Stage 2: justified drops.** A drop carries a typed claim
  (§7.3). The trusted base derives the claim again from the pre-image
  with its own evaluator and its own side-effect check. Claims rest on
  assumptions of two kinds, kept apart: **root** assumptions (the
  flag is on), declared once and reviewed by a person; and **derived**
  ones (every read of `fast_` is `true`), which the trusted base
  proves or lists as unproved. A derived assumption never passes as a
  reviewed one.
- **`requalify`, `spell` and `identifier` edits get no hole.** The
  entities that hold them must be digest-equal under the declared
  rules, as in version 0.
- **Rejected: normalising the pre-image and requiring equality.** The
  verifier would have to reproduce the transform's choices: unwrap or
  keep the braces, drop `true &&` or not, remove an empty `if` or leave
  `;`. Either the normaliser is told the choices (then it checks the
  shape, which is stage 1) or it has a canonical form that both sides
  are reduced to (a far more intricate claim than the digests make
  today). Stage 2 gets the same strength from a per-drop check that is
  small enough to be trusted.

### 9.2 Stage 1: sites, holes and the alignment

Revision 1 exempted "the smallest enclosing entity" of each edit and
then checked only the copied pieces. Review 1 (B1): an edit in one
statement of a function exempted the whole function, so an unrelated
call three lines away could change its overload and still verify. The
exemption is now exactly the bytes the edit owns.

1. **A site.** Each accepted edit made by `replace`, `remove`,
   `insert`, `reorder` or `reopen` on a node is a site. Its pre-image
   side is the node replaced or removed, or the gap between two
   siblings for an insertion; a reorder's is the list. Its post-image
   side is what landed, found through the edit set's offset map (the
   trusted base's own, from the plan's byte edits; `spec/verify.md`
   has it today for spelled pieces). Neighbouring sites in one list
   merge into one; **the elements of the list that lie between the
   merged edits and are not edited are part of the merged site, as
   implicit in-place pieces** (rule 5a counts them in the order
   check: without that, two statements exchanged inside one merged
   site would both read as "in place"). An edit that is only a `spell` or `identifier`
   piece replacing a name, and every edit of `requalify`, is **not a
   site**. Nor are the two insertions design 09 makes (its §15.3
   states this as a condition on this document): **the insertions of
   a wrap** (the braces and headers that reopen a namespace: they are
   in no entity's digest and the members are proved by their keys) and
   **the insertion of a paired using-directive** (proved by WP-143 and
   by the digests of everything after it). A `reopen` is a site in a namespace's member list, which is
   in no entity's digest: it is proved by its members' keys (§10.1).
2. **The holed digest.** The trusted base's entity digest is a hash
   over a tree. The *holed* digest of an entity is the same hash with
   each site replaced by a **hole**: a fixed marker, and, for an
   expression place, the type and value category of the expression
   standing there (the one replaced, before; the one landed, after). A hole
   in a list hashes the same whether it stands for no element or for
   many. Everything else is hashed as always: every node outside the
   holes with its shallow properties (its kind, the callee an
   expression resolved to, its implicit conversions, a declaration's
   type), every name with the key of what it denotes, and the nodes
   that *contain* holes with their own shallow properties.
3. **The alignment obligation.** For every entity that holds a site,
   in every observer: `holed(pre-image entity) == holed(post-image
   entity)`. For every other entity, the full digests are equal as
   today. So every pre-image node outside the edit sites lines up with
   a post-image node of equal digest, which is the ruling on B1. What
   that catches: an `f(x)` outside the hole that now calls another
   `f`; a call **containing** a hole whose callee changed because an
   argument's type did (the callee is a shallow property of the call,
   which is not in the hole); an implicit conversion that appeared at a
   hole's edge (it is on the parent's side); a name after an unwrapped
   declaration that now finds it.
   **The holed digest is half of it** (WP-185 fix round 5, WE-E2,
   ruling (a)). The tree hashes a written type by its canonical form,
   so a name inside an unevaluated operand of a written type
   (`decltype(make(1))`, `W<sizeof(make(1))>`) is in no node; what it
   resolves to is in the flat walk's operand unit, a derived unit keyed
   under the entity, as are the entity's other resolved and
   `default_argument` units. So an entity that holds a site is aligned
   only when, besides the equal holed digests, **its flat derived units
   are equal and determinate on both sides, and its own flat unit is
   determinate** (`spec/digest.md` §15.6). An entity tree's side leaves
   out the `definition` unit and its derived units, which belong to the
   definition tree's side; every other derived unit is compared whole,
   so an edit that changes one (inside a default argument, a `noexcept`
   operand, a constant's initialiser) is not aligned, fail-closed.
   Verify decides through the one entry point `tree::edit_verdict`,
   which takes each side's `FlatSide` (made only by `FlatUnits` from a
   walk of the same image) with its tree or spine, so the flat half
   cannot be left out. **Nor can it be paired wrongly** (WP-185 fix
   round 6, SF-F1): a tree and a `FlatSide` each record their owner
   (the entity's key), their kind (entity or definition tree) and their
   image (`image_id`, a digest of the translation unit's file paths and
   bytes). The verdict refuses, by name (`Mispaired`), when the two
   sides' flat sides are of different units, when a side's flat side is
   of another kind, owner or image than its tree or spine, and when a
   definition side is given on one side only or is not its entity's
   definition. **The definition** is compared either through its own
   tree (a site there: both sides give the definition tree's side) or,
   when only the entity tree holds a site, flat: its own digests and
   its derived units must be equal (N-F5). **On the spine path** the pre
   side's `FlatSide` comes from a flat walk of the pre-image, which
   verify re-parses for every observer it checks; map stores no
   `FlatSide` (no encoding yet), so a caller that holds only the spine
   cannot call the verdict. The spine is content-addressed and holds no
   image, so the caller states the pre-image's `image_id` beside the
   two roots, and a post-image flat side on the pre side is refused;
   the spine's owner and kind are bound by its `a_root`.
4. **Locals.** A local's key is the place of its declaring name. Both
   sides use places mapped through the edit set (a declaration carried
   by a copy maps from its source to its landing), so a reference
   outside a hole to a declaration outside a hole compares equal
   exactly when it is the same declaration.
5. **Inside a hole**, each piece of the landed code has its own
   obligation:

   | Piece | Obligation |
   |---|---|
   | a `copy` | **carried code**: the node at the landing has the node digest of the node at the source, the same type and value category. Sites inside the copy are holes on both sides (carried edits). And it is entered in the **copy ledger** (rule 5a) |
   | a `literal(v)` | a constant of that value and type |
   | a `spell`, `declare` | version 0's spelled obligation, for the variant reduce chose (§6.2); for `declare`, that the entity declared is the created one (§8.7) |
   | a fragment | **shape**: the destination's parse of the fragment's extent has the root syntax and, for each hole, the syntax, part and chain recorded at load (§5.4). Its text is listed as new code |
   | the hole itself, in an expression place | the landed expression has the hole's type and value category, **taken as the place sees them, exactly as §4.3 does**: where the written node is a scalar directly under an lvalue-to-rvalue conversion, or the place applies one to what lands, that conversion is absorbed into the hole on both sides (the hole's type is the converted type, its category prvalue, and the conversion node is not hashed on the parent's side). So `42` replaced by `kAnswer` aligns, and an lvalue landing where the place binds a reference does not. Otherwise equal, unless a structured `expect_changed(node)` entry of `Declared` names the replaced node. An edit's note waives nothing |
   | a wrap | the wrapped node is a copy: carried code. A wrap never coexists with another replacement of the same node (§4.7) |
5a. **The copy ledger: content, not only the frame** (review 2,
   blocker 1; review 3, MF1 and MF2). Rules 3 and 5 prove that the
   frame round the holes is unchanged and that each copy means what
   its source meant. They do not say *how many* copies there are or
   *where* they went. The ledger does, and it is built on three
   checks, none of which takes the reducer's or apply's word:

   **(a) The edit set is what was applied.** The reducer and apply
   are outside the trusted base, so the plan's edit set is a claim
   until checked. For every edited file the trusted base **rebuilds
   the file from the pre-image bytes and the edit set** (each edit's
   pieces rendered by the trusted base's own renderer of a piece: the
   source bytes of a copy, the canonical text of a literal, the chosen
   spelling of a `spell`, a fragment's or `raw` piece's text with its
   holes filled the same way) and requires **byte equality with the
   overlay** that verify parses. Two details (review 4). The
   parentheses of §4.3 and the spaces that keep two tokens apart are
   **decided by reduce and recorded in the edit set as pieces of
   their own** (kind `glue`: exactly `(`, `)` or one space); the
   trusted base's renderer reproduces them from the record and checks
   that a `glue` piece is nothing else, and never decides them again.
   And "the pre-image bytes" are the bytes whose **content hash** is
   the one the shards recorded for the file: the trusted base hashes
   what it reads and compares before rebuilding. Any difference: every unit that
   includes the file is `unaligned`.

   **(b) Every materialisation of a site is checked against its
   pieces.** A site can land more than once: a copy that carries a
   node holding a site carries the site with it (a carried edit), and
   a duplicated copy does so twice. At **each** landing, the trusted
   base checks the landed nodes of that site against the site's own
   pieces, one by one in order, by rule 5 (`spec/edits.md` §7.1 rule 5
   does this today for spellings). A carried hole is therefore never
   "a bool expression" only: `use(fast_ && ok())` carried with its
   inner site must land `use(ok())` at every landing, the `ok()` being
   that site's one copy. In a templated entity this is done **in each
   specialisation's body too**, against the same pieces.

   **(c) Multiplicity is counted per node, with containment.** For
   every pre-image node `n` inside any site or any copy's source, the
   trusted base counts its **instances** in the post-image: one for
   each landing of a copy whose source is `n` or an ancestor of `n`
   (less the landings in which a nested site dropped `n`), plus one if
   `n` is in no site and so stays where it was. `if (c) { A; B; }`
   decided, with `insert(…, copy(B))` elsewhere, gives `B` two
   instances, through two different copies, and `B` is duplicated.

   Each node with at least one instance is then:

   | A source node is | Meaning | Outcome |
   |---|---|---|
   | **in place**: exactly one instance, in the site that replaced a node containing it; and the pieces of that site that are in place, **together with the untouched elements of a merged list site**, stand in their source order | what a claim shape of §7.3 does: the kept operand, the taken branch | nothing listed |
   | **moved**: exactly one instance, in another site, or out of source order within its site | a reorder; a remove with an insert-copy elsewhere; two holes swapping; `free(p); p = nullptr;` exchanged in one merged site | listed: source place, landing place, old and new position |
   | **duplicated**: more than one instance, by any combination of copies and of staying where it was | `insert(after(s), copy(s))`; a hoisted bound that is also left in place; a statement kept by a decided `if` and also copied elsewhere | listed: source place, multiplicity, each landing |

   Every site is then exactly one of:
   - **a justified claim shape**: one claim of §7.3 that the trusted
     base proved (§9.3), whose landed code is the claim's one copy, in
     place, or its literal or name, and nothing else;
   - **a declared shape**: every byte that landed is attributed, by
     (a), to a copy, a literal, a `spell`, a `declare`, a fragment or
     a `raw` piece of the plan, and the report lists the site in full
     (rule 7);
   - anything else (a landing that fails (b); a ledger entry whose
     source or landing the trusted base cannot find): the unit is
     **`unaligned`**.

   This is what makes the three classes sound (the ruling on review
   2's note): in a unit that is `verified-as-declared`, **everything
   outside the holes is proved, and everything inside the holes is
   listed**.
6. **Scope changes are checked again or listed** (review 1, MF7). A
   copy whose source was in a nested scope and whose landing is in an
   enclosing one, and which holds a declaration, changed that
   declaration's lifetime and visibility. The trusted base runs its
   own H2 and H3 (§4.4) from the pre-image tree: destructors of what
   was declared, labels and `switch` bodies at the landing. If they
   pass, nothing is listed. If the trusted base cannot decide (a
   dependent type), the site is listed as "scope change". Outside
   templated entities H1 needs no second check: it is implied by rule
   3. Inside one it is not (a dependent unqualified call has no
   callee in the pattern), and the trusted base runs H1 itself there
   (below).
7. **What is not proved is listed, in full** (review 3, MF2). Per
   site of declared shape, the report shows: the *dropped extents*
   (pre-image bytes in the site with no instance anywhere), and
   **every landed piece, in landing order, by kind**: a copy with its
   source place and its class (in place, moved, duplicated); a literal
   with its value and type; a `spell` or `declare` with the entity and
   the spelling chosen; a fragment's text; a `raw` piece's text. So
   `kTimeoutA` replaced by `0` reads "dropped `kTimeoutA`; landed
   literal `0` of type `int`", not the first half alone. The list is
   the review, and stage 2 shortens it.
8. **The verdict.** A unit with no site whose digests are equal is
   `verified`. A unit whose sites all pass rules 3 to 6 and are each a
   justified claim shape or a declared shape is
   **`verified-as-declared`**, with its list. **Only a unit all of
   whose sites are justified claim shapes can be
   `verified-under-assumption`** (§9.3 rule 8): one moved or
   duplicated copy anywhere in the unit keeps it at as-declared. A run
   is never reported as plain `verified` when it dropped, wrote, moved
   or duplicated code.
9. **A default argument is a site with far readers.** Replacing one
   changes every call that omits the argument, in every unit; those
   calls are not sites. The digest writes a use of a default argument
   by position, so the callers' digests do not change and only the
   site is listed. The report says so at such a site ("read by `n`
   calls"), from the reference count the trusted base has.

A pre-image node is therefore either outside every site (aligned,
equal digest); or inside a site and carried exactly once in place
(equal node digest, nothing listed); or carried otherwise (listed
with its multiplicity and places); or in a dropped extent (listed, or
justified by stage 2). There is no fifth case, and none of the four
is silent about content.

**Templated entities** (review 2, MF1; review 3, MF4). A site in a
templated entity is accepted by the trusted base only under the
condition map enforces (§4.3: neither the replaced node nor any landed
piece contains an instantiation-dependent expression or type), which
the trusted base decides itself on both images; otherwise the unit is
`unaligned`. With that condition the hole's type is a real type, the
copies' names have keys, and the pattern's holed digest means what a
function's does.

*The place* (review 4, blocker 1). A hole with nothing dependent in
it can still sit in a dependent place: in `g(t, kZero)` the pattern
has no callee and no conversion for rule 3 to compare, and only the
specialisations the database instantiates are checked. So, **by the
trusted base's own decision and not only map's**:

- a site whose hole **sits under an instantiation-dependent
  expression, at any depth up to its full-expression**, makes the
  unit **`unaligned`** (map refuses it first with `dependent`, §4.3;
  the trusted base's rule is what holds when a map did not);
- for a **statement site** in a templated entity the trusted base
  **runs H1 itself**: no name that the landing brings into scope, or
  takes out of it, is the identifier of an instantiation-dependent
  unqualified name that follows the landing in that scope. If one is:
  `unaligned`.

Test: `alignment-dependent-place-unaligned` (review 4's
`r4_dependent_place.cpp`: `g(t, kZero)` to `g(t, 0)`, database
instantiates `<int>` only), and
`alignment-templated-unwrap-before-dependent-call-unaligned`.

*The specialisations.* Version 0 compares each specialisation's
derived `definition` unit in full, so every site in a pattern would
fail there. They are compared **holed, at the same sites**:

- **The contract this rests on** (KS9, §15; review 4 checked it at
  the pin): a node of an instantiated body has the written extent of
  the pattern node it was made from, and a non-dependent expression is
  *the same node* in every specialisation. The trusted base finds each
  site in a specialisation's body exactly as in the pattern's. A site
  whose extent has no node in a specialisation (a discarded `if
  constexpr` branch) is no hole there.
- **Hash by position.** Because non-dependent nodes are shared, a
  specialisation's body is a DAG: one node can stand at several
  positions (`(use(a, kTimeout), ...)` expanded `k` times). The
  authentication walk and the holed digest identify a node by its
  **path from the entity's root**, never by its identity, so each
  position is a node of the tree; a site that an expansion repeats is
  then `k` holes of one extent, which the third tie below makes
  `unaligned`. That is fail-closed and stated: a site inside a pack
  expansion is not verified in version 1.
- The specialisation's unit must satisfy rule 3 with those holes and
  rule 5 (and 5a(b)) inside them, with its own concrete types. Why
  this is the same check and not a weaker one: a node that contains
  nothing instantiation-dependent and sits under nothing dependent is
  not changed by instantiation, so the hole and its pieces are the
  pattern's; everything *outside* the hole, which is where
  instantiation differs, is compared in full, per specialisation.
- **A specialisation on one side only.** An edit that makes an
  observer instantiate a specialisation it did not, or stop
  instantiating one, changes that observer's set of derived units,
  which version 0 already reports (a unit with no counterpart is not
  verified). No hole excuses it.
- **A budget per site.** The pre-image side needs a spine per
  specialisation that some observer instantiates. They are
  content-addressed, so one specialisation seen by many observers has
  one; but one site in `SmallVector` is about 3 000 specialisations
  in LLVM, some 8 MB. `verify.specialisation_budget` (default 256
  specialisations per site, counted across the run in reduce): past
  it the specialisations beyond the budget are **`unaligned`**, with
  the reason, and the report says how many.
- **If the contract is ever withdrawn**, the fallback is the trusted
  base's, not map's (one observer's map cannot know what another
  instantiates): every site in a templated entity that any observer
  instantiates is `unaligned`.

Tests: `alignment-specialisation-holed-at-pattern-extent` (a flag
test in a function template, three instantiations: each unit aligned),
`alignment-specialisation-outside-hole-differs-fails` (the edit
makes a call outside the hole resolve to another overload in one
specialisation only: that unit fails, the pattern's passes),
`alignment-specialisation-shared-node-hashed-by-position`,
`alignment-specialisation-pack-expansion-unaligned`,
`alignment-specialisation-budget-exceeded-unaligned`,
`alignment-specialisation-on-one-side-only-not-verified`.

The heavier choice, sites with dependent content mapped into each
specialisation, stays in §17. The cost is stated: a flag test whose
branches hold dependent code is not removed in version 1.

**What the trusted base must newly compute, and what it costs.** Three
things: the holed digest on both images, the rebuilt files of rule
5a(a) (linear in the edited files), and the ledger (linear in the
edit set after a sort by source place).

*The tree digest and the authentication tree.* The holed digest is
defined on a **tree digest**: each node hashes its shallow properties
and the root of a balanced Merkle tree over its children's tree
digests. The balance bounds fan-out: a path through a list of 10 000
statements costs 14 sibling digests, not 10 000. The tree digest has
no locations in it (`spec/digest.md` rule 2), and it must not, since
it is compared across the two images. But the trusted base *finds*
sites by location, so locations must be authenticated separately
(review 3, MF3). Beside the tree digest the same walk computes an
**authentication tree**: each node hashes its tree-digest shallow
part, its **extent relative to the entity's first byte** (offset and
length in the file's bytes; for a node from a macro expansion, the
extent of the written invocation or argument that spells it, and a
flag), whether it is **written or implicit** (plus its expression
hole metadata, if an expression), and the Merkle root of its
children's authentication hashes — where every authentication leaf
and internal Merkle node commits the corresponding child/subtree's
**tree-digest summary** (`Hash` or `SL_2(F_p)` matrix) alongside
its authentication hash, bounding box, `any_unknown` flag, and child
count (`spec/digest.md` §15.3). Both roots are stored by the
trusted base's code for every entity **of a file in which the shard
made a structural claim** (64 bytes per entity; files without claims
store nothing new).

*The spine.* Post-image: verify parses it already and hashes each
entity that holds a site once. Pre-image: verify does not parse it,
so map stores a **spine** for each entity in which the shard made a
structural claim (guarded ones included, since reduce decides later):
along the path from the entity's root to each site **and to every
copy source inside a site** (review 4, MF3: the sources of `copy(A)`
and `copy(B)` in a decided `if (c) { A; B; }` are grandchildren of
the hole, and rule 5's node digests and rule 5a(c)'s containment
would otherwise rest on what map said about them). A copy source
**outside every site** needs no spine: it is still there in the
post-image, aligned by rule 3, and the trusted base reads its digest
and extent from the post-image tree. Along each path, for each node its
shallow digest, extent and written flag, and the `O(log fan-out)`
Merkle siblings at each level (both hashes). From a spine the holed
digest for *any subset* of the claimed sites is computed without the
tree.

*What the trusted base checks about a spine before using it*:

1. **It is this entity's, extents and pruned `t`-summaries included.**
   The spine with no hole recomputes to a tree-digest root and an
   authentication root (with every pruned block's `t`-summary committed
   into the authentication Merkle nodes, `spec/digest.md` §15.3); both
   must equal the stored ones, which trusted code wrote beside the
   entity digest the pre-image comparison already rests on, and any
   indeterminate tree or inconsistent `FullTree` cache is rejected. A
   spine made for another tree, with an altered extent, or with malleable
   pruned `SL_2` blocks fails here and the unit is `unaligned`.
2. **The hole is found, not claimed, and the spine goes deep enough.**
   From the plan's byte edit the trusted base walks the spine down:
   at each node, if exactly one child's extent covers the edit's
   bytes, it descends. The spine must **reach a node none of whose
   children covers the edit**, and must show it: at that node it
   carries the extents of the children that bracket the edit's range,
   authenticated as adjacent leaves of the node's Merkle tree. A
   spine that stops higher (at `f(0)`, for an edit of the `0`) is
   rejected: `unaligned`. The hole is that node, or, in a list, the
   run of its children the edit's range touches. Ties:
   - **an implicit node is never a hole**: the hole is the written
     node, and implicit nodes round it stay on the parent's side (the
     one absorbed conversion of rule 5 excepted);
   - several written nodes of **equal extent**, in a macro or not
     (`Foo(x)` is a functional cast over a construction; every `T(v)`
     in a specialisation is): the **outermost** is the hole;
   - a **zero-length insertion at a child's first or last byte** is
     not covered by that child: a child covers an insertion only when
     the position is strictly inside it. So an insertion before a
     statement is a gap in the list, never a hole inside the
     statement;
   - a byte range that **spells more than one node** (a macro
     argument expanded twice): `unaligned`.

*Sharing and bounds.* A spine is **content-addressed**: its key is
the hash of its entity's two roots and its set of places. **Every
shard** that made the claims writes the entity's two roots (64 bytes)
and the spine's key (32 bytes). **One shard writes the body**: the
shard of the unit that owns the file under [02](02-pipeline.md) §4's
ownership, or, for an entity no owner parsed in that form (a
specialisation, another configuration), the first shard in unit order
that has the key; reduce checks that every key some shard names has a
body, and a missing body is `unaligned` for the units that need it.
Four thousand observers of one header that make the same claims
therefore store one spine and four thousand 96-byte records.
Size per site: depth × (shallow digest, extent + log₂ fan-out sibling
pairs), about 10 × 4 × 64 bytes = 2.6 kB before paths in one entity
share their upper part (§13). Depth is not bounded (a long chain of
`+` is a path as deep as it is long), so: **when an entity's spines
would be larger than its whole authenticated tree, map stores the
tree instead**, and the trusted base uses it the same way.

An observer that sees an entity edited by a claim it did not make
itself (a configuration that parsed the header differently) has no
spine for it: it re-parses its pre-image in verify, for that unit
only. **That fallback is bounded**: at most `verify.reparse_budget`
units per run (default: the larger of 16 and 1% of the run's units),
each under the memory budget of a map worker. Units beyond the budget,
and a unit whose pre-image cannot be re-parsed, are reported
`unaligned` with the reason, which is not a pass; the report gives
the count, and a run that hits the budget says so in its summary.

Why this is sound without trusting the transform: the worst a buggy
or hostile transform can do under stage 1 is put the wrong thing
*inside its own holes*, and every byte there is a checked copy, a
checked name, a checked literal, or listed. It cannot change the
meaning of anything outside them.

### 9.3 Stage 2: typed claims, root and derived assumptions

```cpp
expect_assumed(roots, "the flag fast_path has shipped", {.when = go});
expect_constant(m, constant(true), "copied from the flag in every constructor", {.when = go});
replace(e, copy(kept), {.when = go, .because = because_neutral(gone, a)});
```

1. **A claim is typed and small** (§7.3): `neutral`, `decided` or
   `constant`, the place of one node, and the assumed sites with their
   values. The trusted base, per observer, on the pre-image tree
   (re-parsed for the units that hold a claim, or from what map stored
   by the trusted base's code: package API-V2 decides, and both are sound):

   | Claim | The trusted base checks, itself |
   |---|---|
   | `neutral(x)` | `x`'s parent is a **built-in** `&&` or `\|\|` (the node is the built-in operator, not a call of `operator&&`); `x` evaluates under the assumptions to that operator's neutral value; `x` has no side effect; the site replaces the parent and carries the other operand by a copy |
   | `decided(c)` | `c` is where §7.3 allows; it evaluates to a boolean `v`, and **`v` is `false` if the construct is a loop**; no side effect; a `do`/`while` body holds no `break` or `continue` bound to it; the part not taken holds no `co_await`, `co_yield` or `co_return`; the `if` has no init-statement and no declaration in its condition; the part not taken holds no label reachable from outside it; the site replaces the construct and carries the part taken by a copy (or removes it, or leaves a null statement, when there is none) |
   | `constant(e)` | `e` evaluates to `v`; no side effect; the site replaces `e` by the literal of `v` |
   | `same_value(e)` | the four conditions of §7.3, decided by the trusted base: one cv-unqualified scalar non-pointer type after lvalue-to-rvalue; both evaluate with no side effect to **equal value representations** (padding bits not compared); the landed expression is usable in constant expressions (so a `const int` with a dynamic initialiser fails); the site is one `spell` (or one literal) in a place that takes a prvalue, with the edge conversion absorbed as §9.2 rule 5 says |

   A claim that holds makes the dropped extents it names **justified**:
   they leave the list. A claim whose evaluation gives *another* value
   is a finding. A claim the trusted base cannot evaluate is not
   proved, and its drops stay listed.
2. **Run-time semantics.** The trusted base evaluates as §7.2 rule 1
   says: not manifestly constant-evaluated. It never folds
   `std::is_constant_evaluated()` or `if consteval` to their
   compile-time answer. A user's `operator&&` or `operator||` is never
   neutral and never short-circuits: the table's first check fails.
3. **Every assumed site must be accounted for.** An assumed site in a
   claim is accepted only if it is (a) a **root**: a site of
   `Declared.assumptions`, or (b) a **read of a proved constant**: an
   expression that names a variable of `Declared.constants`, with the
   listed value, classified as a read by the trusted base's own
   classification. Any other assumed site is a finding ("undeclared
   assumption"). An assumption is one expression site: the list never
   says "every call of `isOn` in the unit".
4. **Root assumptions** (`expect_assumed(roots, why, {.when})`) are
   the reviewed input: place, value, reason, shown first in the
   report, together with the calls inside each assumed node (which the
   assumption makes unevaluated: §7.2 rule 5). A root at a place where
   the trusted base finds no expression of that type is a finding.
   Nothing else is checked about a root; that is what "assumed" means,
   and it is why only a person's flag belongs here.
5. **Derived assumptions** (`expect_constant(x, v, why, {.when})`):
   "the variable `x` holds `v` wherever it is read". The trusted base
   **proves** it across the run, from facts it gathers itself in every
   observer, or marks it unproved. Review 2 (blocker 3) broke the
   first rule with a `memset` of `*this`; review 3 broke the second
   with the other direction (`bit_cast<C>(zeros)`, a `C *` made from
   a byte buffer), with code that exists only in instantiations, and
   with a static read before its dynamic initialisation. The rule is
   closed over **every way a `C` can come into being or be written**:

   **What is scanned.** Both scans below, of references to `x` and of
   conversions, run over **every function body in every observer,
   instantiated bodies included** (each specialisation any observer
   instantiates, implicit instantiations too), **library and system
   headers included**. **A specialisation that is used but that no
   observer has a body for** (declared by `extern template`, or
   explicitly instantiated in a library outside the database) **is an
   undefined function** for this rule, whatever its pattern says: the
   trusted base does not instantiate it, and the constant is unproved
   if it is a member or friend of `C`, and "within the database" at
   best if a `C` reaches it (review 4, MF1: `extern template void
   wipe<Engine>(Engine &)`). A splice of a reflection of `x`
   (`obj.[:r:]`) is a reference to `x`. A pattern's body is not enough: `static_cast<D
   *>(this)->x = false` in a CRTP base and `memset(&t, …)` in a
   function template name no `x` and no `C` until instantiated. In
   what follows, "**holds a `C`**" means: `C`, a class with `C` as a
   base or a non-static member at any depth, or an array of either.

   - *The variable.* `x` is a non-static data member of a class `C`
     that is **not an aggregate in any observer** (a constructor
     behind `#ifdef` makes it one in some), not a union, and not a
     member of a union at any depth in any observer, **instantiated
     classes included** (`std::optional<C>`, `std::variant<…, C>`); `x` is not
     `mutable`, not `volatile`, not a reference, not a bit-field with
     fewer bits than `v` needs. Or `x` is a namespace-scope or static
     variable with one definition that is **constant-initialised**,
     to `v` (a dynamically initialised one is zero before its
     initialiser runs, and another initialiser may read it then:
     unproved).
   - *Everyone with access is visible.* **Every member function,
     member template, constructor, destructor and friend that `C`
     declares** in any observer is **defined in some observer** (a
     friend class: every member of it likewise; a friend or member
     template: its definition). A defaulted or implicit special member
     counts as defined: a copy or move takes `x` from an object for
     which the claim holds. A **constructor template** or an
     **inheriting constructor** (`using Base::Base;`) is an
     initialisation the rule below cannot enumerate: unproved.
   - *Every initialisation gives `v`.* Every constructor definition,
     in every observer that has it, either delegates, or initialises
     `x` (its mem-initialiser, or the default member initialiser when
     it has none) by an expression that evaluates to `v` under the
     **root** assumptions only.
   - *Every use of `x` is a read.* Every reference to `x` is the
     target of a mem-initialiser or a read (an lvalue-to-rvalue
     conversion directly on it). A write, an address, a binding, a
     capture by reference, a pointer to member, a use the trusted base
     does not classify: unproved.
   - *A `C` never goes out to bytes.* No expression whose type is, or
     points or refers to, something that holds a `C` converts to `void
     *`, or to a pointer or reference to `char`, `signed char`,
     `unsigned char` or `std::byte`; none is the operand of
     `reinterpret_cast` (or of a cast that resolves to one) or of a
     **bit-cast node** (`std::bit_cast` and `__builtin_bit_cast` are
     one node kind; the rule names kinds, never library functions);
     `this` inside `C` included (`memset(this, …)`: the implicit
     conversion to `void *` is a node). And three ways out that are
     not conversions (review 4, MF2): **an operand of an `asm`
     statement** that holds a `C` or points to one (`"+m"(e)`, as
     `DoNotOptimize` writes); **a pointer or reference to something
     that holds a `C` passed as a variadic argument** (`ioctl(fd, X,
     &e)`: no conversion happens at the call); **`dynamic_cast<void
     *>` of a pointer to `C` or to any base of `C`** (a `Base *` does
     not "hold a `C`", and the result points at the whole object).
   - *A `C` never comes in from bytes.* No conversion **to** a pointer
     or reference to something that holds a `C` from `void *`, from a
     byte pointer, or by `reinterpret_cast` (a `static_cast<C *>` of a
     `void *` is one); no bit-cast node whose result holds a `C`; no
     **launder node** (`std::launder`, `__builtin_launder`) and no
     `start_lifetime_as` (or `_array`) whose type holds a `C`.
   - *No `C` is created in storage someone else holds.* **No
     new-expression with placement arguments creates something that
     holds a `C`** (that includes `std::construct_at`, whose
     instantiated body is such an expression; a `C` in a standard
     container is therefore unproved; `new (std::nothrow) C` is
     banned with the rest, which is broader than needed and
     harmless).
   - *Closed world.* Every observer that includes a file declaring `C`
     was examined (§8.2 rule 4, with a unit whose preprocessing failed
     counting as including it).

   The three storage bullets are **a ban on these constructs**, each
   a kind of node the trusted base can see; they are not an analysis
   of where a pointer goes, and not a claim that no other route
   exists (revision 4 said placement new was "the only remaining
   route", and review 4 found three more). Any one of them, anywhere,
   makes the constant unproved, with the place. Not covered, and said
   in the report's notes: a write through a base's tail padding, or
   through the reused padding of a `[[no_unique_address]]` member
   (undefined behaviour, but in real code).

   **Proved** means proved over what the database shows, and the
   label says which. It is "**proved within the database**" unless
   all of these hold, when it is "proved": `x` is private; every
   member and friend is defined in observers (above); and **no
   pointer or reference to something that holds a `C` is passed to,
   returned from, or stored where it is visible to, a function with
   no definition in any observer** (an `opaque(Engine *)` in another
   library can do everything this rule bans; a specialisation with no
   body in any observer is such a function). A non-private member
   and a namespace-scope variable are always "within the database".
   **Unproved**: it is listed as unproved, with the reason and the
   place, every claim that rests on it is unjustified, and its drops
   stay in the review list. The transform's own guard (§10.2 computes
   the conditions it can with facts) is what keeps the edit from being
   made when they fail; the trusted base's proof is what keeps a
   transform that computed them wrongly, or not at all, from getting a
   verdict it has not earned.
6. **The two counterexamples of review 1**, as tests of the rule:
   - `fast_ && other.isOn()`: the claim for dropping `other.isOn()`
     would need that call as an assumed site. It is not a root (the
     transform's `flag_test` gives it no guard: `other` is not a
     switch object that names the flag) and not a read of a proved
     constant. The transform does not assume it (§10.2); a transform
     that did would get "undeclared assumption".
   - `Engine(int) : fast_(false)` in another translation unit, while
     `Engine() : fast_(flag.isOn())` is in this one: that unit's
     constructor definition initialises `fast_` to `false`, so rule 5's
     third condition fails for the value `true` (and, with two
     constructors disagreeing, for `false` too). The constant is
     unproved. In the transform, `always_true[fast_]` and
     `always_false[fast_]` both get a false contribution, so neither
     guard holds and no edit is made.
7. **Macros and configurations.** A dropped extent that holds a macro
   invocation is never justified: what was evaluated is the expansion,
   what is deleted is the invocation, and another observer may expand
   it to something else. It stays listed. And a claim or a derived
   constant whose evaluation **read a constant that depends on the
   configuration** (`const bool kDebug = DEBUG_LEVEL > 0;`: the
   initialiser holds a macro expansion, or a `#if` chose the
   definition) is listed as **configuration-dependent**, with the
   macro's name: it was proved for the configurations the database
   holds and for no other.
8. **The verdict.** A unit **every site of which is exactly one
   justified claim shape** (§9.2 rule 5a) is
   **`verified-under-assumption`**, naming the roots' reasons and the
   proved constants (each "proved" or "proved within the database",
   and any marked configuration-dependent). Any site that is only a
   declared shape, that is, any unjustified drop, any fragment text,
   any moved or duplicated copy, any unproved constant, keeps the unit
   at `verified-as-declared`; anything unaccounted makes it
   `unaligned`. (`fold.h`'s
   `static_cast<bool>(…)` is fragment text; a later rule may accept
   named conversions. Not in version 1.)

**Two evaluators, not one** (the coordinator's ruling on Q8). The
host's fold and the trusted base's are separate implementations with
no shared crate. The trusted base uses Kiln's evaluator with assumed
nodes (KS6) when it lands, and before that its own checker for
exactly the interim grammar of §7.5 (`!`, built-in `&&`, `||`, `?:`,
`==`, `!=`, parentheses, conversions to `bool`, and Kiln's plain fold
at the leaves). What it cannot evaluate is unproved, never assumed. A
differential test runs both over every boolean expression of the
corpus under random site assumptions and requires that they never
give different values (one may be null where the other is not).

### 9.4 Removed entities and layout

`expect_removed(e, why)` adds `e` to `Declared.removed` (the list
exists, `spec/verify.md` §2). Proposed check: the entity is in no
post-image unit; **every pre-image reference to it lies inside a
dropped extent**; nothing else differs. (Revision 1 added "or a shaped
exemption"; there is none any more.)

A removed data member changes the layout of its class, and every unit
that depends on the layout has a different digest.

```cpp
expect_layout_changed(cls, "flag member removed", {.when = go});
```

One line **per class whose layout changes**: the class itself, and
each class that contains it by value or derives from it, which the
transform lists (`view::expect_layout_changed_through` walks
`variables_of` and the derived classes it can see, in every unit, and
equal declarations collapse). It adds the classes to a new list
`Declared.layout`. Proposed handling (review 1, MF8):

1. **Only the listed classes' layout fields are masked**: the size,
   the alignment and the member offsets of a class in
   `Declared.layout`. The trusted base's digest keeps those in fields
   of their own (KQ1's field list says which they are), and the masked
   comparison leaves out exactly those fields of exactly those
   classes.
2. **Any other difference is a finding.** In particular a *constant
   computed from* the layout (`sizeof(Engine)` folded into an array
   bound, a `static_assert`, a template argument) is a different
   constant in the post-image, it is not a layout field, and it is a
   finding: revision 1 masked "constants computed from them", which
   would have hidden any constant that happened to change. Until
   values carry provenance (§17: "this constant is `sizeof(Engine)`"),
   such a unit fails verification and a person decides, with
   `expect_changed` on the expression if the change is intended.
3. A class in the list whose layout did not change, or a class whose
   layout changed and is not in the list, is a finding.
4. The report shows the listed classes as one block: the reason, the
   number of units and entities that differ only in masked fields, and
   the entities outside the compilation database's own code among
   them. The verdict is `verified-as-declared`.
5. **What it does not prove**, stated in the report whenever the list
   is not empty: nothing that reads the object's bytes without naming
   the member is seen (`memcpy`, serialisation, `offsetof` written in
   a macro the run does not own, another binary's expectation). 07
   §2.3's limit stands.

### 9.5 What changes in `spec/verify.md`, in one list

For the coordinator; each is a package of §16.

| Change | Section there |
|---|---|
| `Declared` gains guards' *results* only: reduce writes the declared changes whose guards held; the trusted base never evaluates a guard | §2 |
| sites and holes derived from the edit set (the node none of whose children covers the edit); the tree digest, the authentication tree, the holed digest and the spine with its cross-checks; edited files rebuilt and compared with the overlay; the copy ledger with per-node multiplicity; every landed piece listed; `verified-as-declared`; `unaligned` | §2.2, §3 |
| a specialisation's derived definition unit is compared holed at its pattern's sites | §2.2 |
| a `changed` or created entity's post-image key is not the pre-image key of another entity in any observer (§10.3) | §2.1 |
| a site under an instantiation-dependent expression is `unaligned`; H1 by the trusted base in templated entities; the specialisation budget | §2.2 |
| a wrap's insertions and a paired directive's insertion are not sites (09 §15.3) | §2.2 |
| a `changed` entity is identified in its users' digests by the place of its declaration, mapped through the edit set (§10.3) | §2.2 |
| node digests; carried-code, literal, shape and hole-type obligations; the trusted base's own H2 and H3 | §10 (beside the spelled obligation) |
| `Declared.assumptions` (roots), typed claims, the trusted base's checker, `verified-under-assumption` | new |
| `Declared.constants` (derived) and its cross-observer proof; "proved within the database"; configuration-dependent | new |
| `Declared.existing` and `existing_local` may come from a transform (`expect_existing`); WP-144 unchanged otherwise | §2.1 |
| `Declared.removed` checked as above; `Declared.created` for `prospective` entities | §2 |
| `Declared.layout`, masking of the listed classes' layout fields | new |
| the namespace rule's `kept` entries may come from a transform (`expect_kept`), not only from `slip declare`; a namespace definition's name has no obligation of its own (§10.1) | §2.1, §2.3 |
| only a structured entry waives an obligation; a note never does | §2.2 |

## 10. The reference transforms, in full

All code in this section is against the names of §3 to §8 and was
checked for syntax as said at the top. L2 headers are ordinary C++ over
`<slip/meta.h>`; nothing in them is privileged.

**The count.** `text`: 0. `cat`: 0. `copy(range)`: 0. `source_text_of`:
0. The strings that remain are not code: the names given to `lookup`
(transform parameters, from `-D`), fact names, report messages, the
new namespace's identifier (a parameter, through `identifier`), and
two fragment texts, which hold keywords and punctuation only:
`static_cast<bool>(${x})` and `;`. The migration writes no fragment
at all since `reopen` and `insert_using_directive` exist.

### 10.1 The namespace migration (01 §9.2)

`<slip/view.h>`, shared by all the transforms below:

```cpp
// <slip/view.h> (L2): names for shapes of the written tree. Ordinary C++ over <slip/meta.h>.
#pragma once
#include <slip/meta.h>
#include <algorithm>
#include <utility>

namespace slip::view {

consteval bool is(info node, syntax s) { return node && syntax_of(node) == s; }
consteval bool is_if(info node) { return is(node, syntax::if_statement); }
consteval bool is_block(info node) { return is(node, syntax::compound); }
// The built-in operator only: `a && b` that calls a user's `operator&&` evaluates both operands.
consteval bool is_logical(info e, op o) { return is(e, syntax::binary) && operator_of(e) == o && !callee_of(e); }

// The outermost expression `e` is part of.
consteval info full_expression_of(info e) {
  for (info p = parent_node_of(e); is_expression(p); p = parent_node_of(e)) e = p;
  return e;
}

// Whether `node` is `outer` or lies inside it.
consteval bool within(info node, info outer) {
  for (; node; node = parent_node_of(node))
    if (node == outer) return true;
  return false;
}

// Whether `node` is, or lies inside, a member of the sorted sequence `outers`.
consteval bool within_any(info node, const std::vector<info> &outers) {
  for (; node; node = parent_node_of(node))
    if (std::ranges::binary_search(outers, node)) return true;
  return false;
}

// `object.method()` where `reference` is the written name of the object: the call, or null.
consteval info call_on(info reference, info method) {
  info object = parent_node_of(reference);
  if (!is_expression(object) || part_of(object) != part::object) return {};
  info access = parent_node_of(object);
  if (part_of(access) != part::callee) return {};
  info call = parent_node_of(access);
  return is_call(call) && callee_of(call) == method ? call : info{};
}

// The object expression of a member call, or null.
consteval info object_of_call(info call) {
  info callee = child_of(call, part::callee);
  return is(callee, syntax::member_access) ? child_of(callee, part::object) : info{};
}

consteval void sort_unique(std::vector<info> &v) {
  std::ranges::sort(v);
  v.erase(std::unique(v.begin(), v.end()), v.end());
}

consteval bool inside(info entity, info scope) {
  for (info p = parent_of(entity); p; p = parent_of(p))
    if (p == scope) return true;
  return false;
}

// The constructors of a class as this unit sees them, read once per class.
struct constructor_view {
  info definition;
  bool delegates = false;
  std::vector<std::pair<info, info>> initialisers = {};   // (member, its written initialiser), sorted
};
struct class_view {
  info cls;
  std::vector<info> declared = {};                         // every constructor the class declares
  std::vector<constructor_view> defined = {};              // those this unit has a definition of
  bool open = false;                                       // a constructor template, or inherited constructors
};

consteval class_view constructors_of(info cls) {
  class_view v{cls};
  for (info c : members_of(cls)) {
    if (is_template(c) && is_constructor(c)) v.open = true;          // any specialisation may exist
    if (!is_constructor(c)) continue;
    v.declared.push_back(c);
    for (info d : declarations_of(c)) {
      if (!is_definition(d)) continue;
      constructor_view k{d};
      for (info clause : children_of(d, part::member_initializers)) {
        info target = referent_of(child_of(clause, part::target));
        if (target == cls) k.delegates = true;
        k.initialisers.emplace_back(target, child_of(clause, part::initializer));
      }
      std::ranges::sort(k.initialisers);
      v.defined.push_back(k);
    }
  }
  for (info d : declarations_of(cls))                              // `using Base::Base;`
    for (info m : children_of(d, part::members))
      if (is(m, syntax::using_declaration))
        for (info r : references_within(m))
          if (is_constructor(referent_of(r))) v.open = true;
  return v;
}

// What `k` initialises `member` with: its mem-initialiser, else `otherwise`.
consteval info initialiser_in(const constructor_view &k, info member, info otherwise) {
  auto at = std::ranges::lower_bound(k.initialisers, member, {}, &std::pair<info, info>::first);
  return at != k.initialisers.end() && at->first == member ? at->second : otherwise;
}

// The default member initialiser of a data member, or the initialiser of a variable; else null.
consteval info written_initialiser_of(info variable) {
  for (info d : declarations_of(variable))
    if (info i = child_of(d, part::initializer)) return i;
  return {};
}

// Declares the layout of `cls` changed, and of every class this unit sees holding one by value
// or deriving from it. `seen` stops a second visit.
consteval void expect_layout_changed_through(info cls, std::string_view why, guard when, std::vector<info> &seen) {
  if (std::ranges::find(seen, cls) != seen.end()) return;
  seen.push_back(cls);
  expect_layout_changed(cls, why, {.when = when});
  for (info v : variables_of(cls))
    if (is_data_member(v)) expect_layout_changed_through(parent_of(v), why, when, seen);
  for (info r : references_to(cls))
    if (info base = parent_node_of(r); is(base, syntax::base_specifier))
      expect_layout_changed_through(entity_of(parent_node_of(base)), why, when, seen);
}

}  // namespace slip::view
```

`<slip/refactor.h>`:

```cpp
// <slip/refactor.h> (L2): relocate_namespace. Ordinary C++ over <slip/meta.h>.
#pragma once
#include <slip/meta.h>
#include <slip/view.h>

namespace slip::refactor {

struct relocation { std::string_view from; std::string_view to; };

// Some observer sees the entity as a dependency's (`spec/verify.md` §2.1): a declaration in a
// file the run may not edit, or a specialisation of a dependency's template.
inline constexpr fact<any_of> is_a_dependencys{"declared_by_a_dependency"};

// An entity of the old root stays if a dependency declares it: a fold over every observer, never
// one unit's judgement. An operator none of whose parameter types moves stays too: after the run
// argument-dependent lookup would search only where its arguments' types are.
consteval guard stays(info entity, info old_root) {
  guard g = holds(is_a_dependencys[entity]);
  if (!is_function(entity) || !is_operator(entity)) return g;
  guard no_parameter_moves = always();
  for (info p : parameters_of(entity))
    if (info t = type_entity_of(p); t && view::inside(t, old_root))
      no_parameter_moves = no_parameter_moves && holds(is_a_dependencys[t]);
  return g || no_parameter_moves;
}

// Every entity declared at namespace scope under `ns`, at any depth; the namespaces themselves
// are scopes, not things that move.
consteval void entities_under(info ns, std::vector<info> &out) {
  for (info e : members_of(ns)) {
    if (is_namespace(e)) entities_under(e, out);
    else out.push_back(e);
  }
}

// The members of one written block and of the blocks nested in it.
consteval void members_under(info block, std::vector<info> &out) {
  for (info member : children_of(block, part::members)) {
    if (view::is(member, syntax::namespace_definition)) members_under(member, out);
    else if (entity_of(member)) out.push_back(member);   // not a directive, not a static_assert
  }
}

consteval void relocate_namespace(relocation r) {
  for (info old_ns : lookup(r.from)) {
    if (!is_namespace(old_ns)) continue;
    info root = parent_of(old_ns);
    info new_ns = namespace_in(root, r.to);
    guard complete = examined(old_ns);   // a unit that failed and can name `old` may hold what nobody saw

    // 1. The declared change: owned members of `old` are members of `new`. One line.
    expect_relocated(old_ns, root, r.to, {.when = complete});

    // 2. What each unit knows that the others need, and what stays for it.
    std::vector<info> entities;
    entities_under(old_ns, entities);
    for (info e : entities) {
      contribute(is_a_dependencys[e], is_dependency(e));
      expect_kept(e, "a dependency declares it, or it is an operator on types that stay",
                  {.when = complete && stays(e, old_ns)});
    }

    //    Owned code already in the new root is neither moved nor a dependency's: say so
    //    (`spec/landed/digest/WP-144.md`), or the trusted base maps it back to the old root.
    std::vector<info> already;
    entities_under(new_ns, already);
    for (info e : already) {
      contribute(is_a_dependencys[e], is_dependency(e));
      expect_existing(e, "already in the new root", {.when = complete && !holds(is_a_dependencys[e])});
    }

    // 3. Each owned block. It is renamed if any member moves; a member that stays is then
    //    declared where it was, in a block of the old name opened in place for it.
    for (info block : declarations_of(old_ns)) {
      if (!is_editable(name_range_of(block))) continue;
      std::vector<info> members;
      members_under(block, members);
      guard any_moves = never();
      for (info member : members) any_moves = any_moves || !stays(entity_of(member), old_ns);
      guard renamed = any_moves && complete;
      replace(name_range_of(block), identifier(r.to), {.note = "namespace relocated", .when = renamed});
      for (info member : members) {
        info e = entity_of(member);
        guard here = renamed && stays(e, old_ns);
        try {
          reopen(member, spell(parent_of(e)), {.note = "stays in the old root", .when = here});
        } catch (const error &x) {
          if (x.code() != errc::refused) throw;
          refuse(member, "it stays and its block cannot be reopened for it: " + x.message(), {.when = here});
        }
      }
    }

    // 4. Every written name the relocation can touch: one that denotes something inside `old`,
    //    and one written inside it (it may now find a member of `new` that a dependency declares).
    requalify(references_into(old_ns), {.when = complete});
    requalify(references_within(old_ns), {.when = complete});

    // 5. `using namespace old;` in owned code. The host adds the new root's directive beside it
    //    only where that provably captures nothing; elsewhere step 4 has qualified the uses.
    for (info use : references_to(old_ns))
      if (info directive = parent_node_of(use); view::is(directive, syntax::using_directive))
        if (is_editable(extent_of(directive)))
          insert_using_directive(after(directive), new_ns, {.note = "the new root's view", .when = complete});
  }
}

}  // namespace slip::refactor
```

The transform:

```cpp
// L3: migrate the root namespace. slip run --transform migrate.cpp -DFROM='"legacy"' -DTO='"acme"'
#include <slip/refactor.h>
#if !defined(__slip_lib_meta_requalify) || !defined(__slip_lib_meta_facts)
#error "this transform needs requalify and facts"
#endif

consteval void transform() {
  slip::refactor::relocate_namespace({.from = FROM, .to = TO});
}
```

What the code relies on, and what it leaves to others:

- **What moves is a fold, not a local judgement.** A unit that sees
  only `namespace legacy { class raw_stream; }` in an owned header
  cannot know that a dependency declares `raw_stream`. Some other unit
  does and contributes; `stays(e)` is the guard; the reopening of the
  block and the spelling of every use (§6.2) follow it. All observers
  of a header write the same edits under the same guards, so they
  collapse.
- **Nested namespaces** (review 1, MF5). `entities_under` contributes
  for every entity at any depth, and `members_under` walks nested
  blocks, so `legacy::detail::X` has its fact and its stance. A
  namespace is a scope and never "stays": `legacy::detail` exists
  after the run under both roots if some member stays and some moves.
- **Owned code already under the new root** is declared existing
  (`expect_existing`, §6.2, WP-144), under the fold that no dependency
  declares it; without that the trusted base would map it back to the
  old root and report it removed.
- **A specialisation of a dependency's template stays**, and the code
  has no case for it: `is_dependency` is the trusted base's judgement
  and already says so (§6.2, the answer to Q5).
- **A member that stays is reopened in place** (`reopen`, §4.9). It
  is not moved, so a member holding `#ifndef NDEBUG` is not refused,
  the order of declarations is kept, and there is no second edit to be
  atomic with. A member whose block cannot be reopened (its braces are
  a macro's) gets a `refuse` **under the guard** `renamed && stays`:
  if it turns out to move with everything else, there is no stance.
- **The name of a namespace definition carries no obligation of its
  own.** `replace(name_range_of(block), identifier(to))` is an
  `identifier` edit: no site, no hole (§9.2). It is proved by its
  members: each member's entity has, post-image, the key the declared
  rules give it (`relocated`, or `kept`), which is version 0's digest
  equality under the namespace rule. A block renamed wrongly makes its
  members' keys wrong, in every observer.
- **Operators.** `stays` keeps an owned operator whose operand types
  all stay (§6.2). Uses of operators are checked by
  `requalify(references_within(…))` through R6b and are kept or
  refused, never edited.
- **`using namespace legacy;`** gets the new root's directive beside
  it only under the guard the host proves (§6.4); otherwise step 4's
  spellings are already qualified. The old directive is left: when
  nothing visible from a unit stays in `legacy`, that unit's
  post-image does not parse, which verification reports per unit.
  Removing it needs "does any header this file includes declare a
  kept member", a fact keyed by file; it is a stated limit of this
  library and the first thing M4's native path must also answer.
- **The scope of "complete".** `examined(old_ns)`: every unit that
  includes a file with a block of the old root. A unit elsewhere in
  the database that fails to parse cannot name the namespace and does
  not stop the migration.
- **The rules of §6.2 do the per-reference work**; the library has no
  case analysis on `how_found`. 01 §9.2's `switch` is gone, with its
  `cat`.
- **Not handled, and reported or found by verification, not papered
  over:** namespace aliases of the old root (left; R3 keeps uses
  through one where the alias still names the path); a namespace
  opened by a macro; everything in the table of §6.6.
- **Against the native path.** The native `relocate_namespace` is M4's
  product path and is specified by design 09, which also owns the
  rules this library leans on (the banner of §6); review 2's findings
  on `stays` (ADL customisation functions, hidden friends, dependency
  templates) are fixed there, and this library follows 09 when it
  merges. This transform must produce the same edit set on the M4
  corpus; package API-L2 makes that the test. Where they differ,
  one is wrong, and the verifier says which.

### 10.2 Remove a feature flag (07 §2), the three forms

`<slip/fold.h>`:

```cpp
// <slip/fold.h> (L2): leave the residual of code under an assumption. Ordinary C++ over
// <slip/meta.h>; it writes no code of its own but one cast and one null statement, both fragments.
// Every edit that drops code says why (`because`): the trusted base checks the claim itself.
#pragma once
#include <slip/meta.h>
#include <slip/view.h>

namespace slip::fold {

// Replace statement `s` by `branch`, which is one of its parts, or by nothing if there is none.
// A block is unwrapped if the host's checks allow it (08 §4.4) and keeps its braces if not.
consteval void replace_by_branch(info s, info branch, const edit_options &o) {
  try {
    if (!branch) return remove(s, o);
    if (view::is_block(branch)) return replace(s, copy(branch, part::statements), o);
  } catch (const error &e) {
    if (e.code() != errc::refused) throw;
    if (!branch) return replace(s, statement<";">(), o);   // the only statement of its parent
    report(branch, severity::note, "the block keeps its braces: " + e.message());
  }
  replace(s, copy(branch), o);
}

consteval edit_options with(edit_options o, justification why) {
  o.because = why;
  return o;
}

struct pass {
  const assumptions &a;
  const edit_options &o;
  bool emit;                       // false: only check
  std::vector<info> dropped = {};  // nodes this pass leaves out of the result
};

consteval bool is_neutral(info e, const assumptions &a, bool unit) {
  value v = constant_value_of(e, a);
  return v && is_boolean(v) && as_boolean(v) == unit && !may_have_side_effects(e, a);
}

consteval bool walk(info e, pass &p);

// `e` becomes its part `kept`; `gone` is evaluated no more, for the reason `why`.
consteval bool keep_only(info e, info kept, info gone, justification why, pass &p) {
  p.dropped.push_back(gone);
  if (!walk(kept, p)) return false;
  if (!p.emit) return true;
  edit_options o = with(p.o, why);
  try {
    replace(e, copy(kept), o);
  } catch (const error &x) {       // `b && n` is a bool prvalue and `n` need not be; only there is a cast right
    bool logical = view::is_logical(e, op::logical_and) || view::is_logical(e, op::logical_or);
    if (x.code() != errc::refused || x.why() != refusal::type || !logical) throw;
    replace(e, expression<"static_cast<bool>(${x})">(copy(kept)), o);
  }
  return true;
}

// Top-down over an expression. False where something that must go may have a side effect.
consteval bool walk(info e, pass &p) {
  if (value v = constant_value_of(e, p.a)) {
    if (constant_value_of(e)) return true;                 // constant without the assumption: not ours
    if (may_have_side_effects(e, p.a)) return false;
    if (p.emit) replace(e, literal(v), with(p.o, because_constant(e, p.a)));
    p.dropped.push_back(e);
    return true;
  }
  if (view::is_logical(e, op::logical_and) || view::is_logical(e, op::logical_or)) {
    bool unit = operator_of(e) == op::logical_and;         // the value that leaves the other operand
    info l = child_of(e, part::left), r = child_of(e, part::right);
    if (is_neutral(l, p.a, unit)) return keep_only(e, r, l, because_neutral(l, p.a), p);
    if (is_neutral(r, p.a, unit)) return keep_only(e, l, r, because_neutral(r, p.a), p);
  }
  if (view::is(e, syntax::conditional)) {
    info c = child_of(e, part::condition);
    if (value v = constant_value_of(c, p.a); v && is_boolean(v)) {
      if (may_have_side_effects(c, p.a)) return false;
      p.dropped.push_back(c);
      bool on = as_boolean(v);
      return keep_only(e, child_of(e, on ? part::then_branch : part::else_branch),
                       child_of(e, on ? part::else_branch : part::then_branch), because_decided(c, p.a), p);
    }
  }
  bool ok = true;
  for (info c : children_of(e))
    if (is_expression(c) && !walk(c, p)) ok = false;
  return ok;
}

// A full expression: as the test of an `if` it decides the statement, otherwise it is shortened.
consteval bool visit(info full, pass &p) {
  info s = parent_node_of(full);
  if (view::is_if(s) && part_of(full) == part::condition && !child_of(s, part::init))
    if (value v = constant_value_of(full, p.a); v && is_boolean(v)) {
      if (may_have_side_effects(full, p.a)) return false;
      bool on = as_boolean(v);
      info gone = child_of(s, on ? part::else_branch : part::then_branch);
      if (gone) p.dropped.push_back(gone);
      p.dropped.push_back(full);
      if (p.emit)
        replace_by_branch(s, child_of(s, on ? part::then_branch : part::else_branch),
                          with(p.o, because_decided(full, p.a)));
      return true;
    }
  return walk(full, p);
}

// Request the edits that leave, of every full expression holding one of `assumed`, what remains
// under `a`. All or nothing: false, and no edit, if any site must be refused (each is reported).
consteval bool simplify(const std::vector<info> &assumed, const assumptions &a, const edit_options &o) {
  std::vector<info> roots;
  for (info e : assumed) roots.push_back(view::full_expression_of(e));
  view::sort_unique(roots);

  pass check{a, o, false};
  bool ok = true;
  for (info f : roots)
    if (!visit(f, check)) {
      report(f, severity::review, "what the assumption removes here may have a side effect");
      ok = false;
    }
  if (!ok) return false;

  view::sort_unique(check.dropped);          // an edit inside what another edit drops would be buried
  pass emit{a, o, true};
  for (info f : roots)
    if (!view::within_any(parent_node_of(f), check.dropped)) visit(f, emit);
  return true;
}

}  // namespace slip::fold
```

The transform:

```cpp
// L3: remove a feature flag that has shipped (07 §2, the three forms).
//   slip run --transform remove_flag.cpp -DSWITCH='"Switch"' -DTEST='"Switch::isOn"'
//            -DFLAG='"fast_path"' -DVALUE=true
#include <optional>
#include <slip/fold.h>
#include <slip/meta.h>
#include <slip/view.h>
#if !defined(__slip_lib_meta_tree) || !defined(__slip_lib_meta_facts) || !defined(__slip_lib_meta_rounds)
#error "this transform needs the written tree, facts and rounds"
#endif

using namespace slip;

namespace {

constexpr fact<all_of> names_flag{"names_flag"};      // every initialisation of the switch object names FLAG
constexpr fact<any_of> blocked{"blocked"};            // some use could not be handled
constexpr fact<key_set> copies{"copies"};             // bools some constructor initialises from a test of the flag
constexpr fact<any_of> defined{"defined"};            // some unit has the constructor's definition
constexpr fact<all_of> always_true{"always_true"};    // every constructor defined anywhere gives the bool `true`
constexpr fact<all_of> always_false{"always_false"};
constexpr std::string_view why = "the flag " FLAG " has shipped";

using cache = std::vector<view::class_view>;
consteval const view::class_view &constructors(info cls, cache &c) {
  for (const view::class_view &v : c)
    if (v.cls == cls) return v;
  c.push_back(view::constructors_of(cls));
  return c.back();
}

// ---- which calls are tests of the flag: decided per call, never per unit ----------------------

// `init` is the written initialiser of a switch object, or null.
consteval bool names_the_flag(info init) {
  if (!view::is(init, syntax::construction)) return false;
  auto args = arguments_as_written(init);
  if (args.size() != 1) return false;
  value v = constant_value_of(args[0]);
  return v && is_string(v) && as_string(v) == FLAG;
}

// If `call` is TEST on an object that can be the flag: what must hold elsewhere for it to be.
consteval std::optional<guard> flag_test(info call, info is_on) {
  if (!is_call(call) || callee_of(call) != is_on) return std::nullopt;
  info object = view::object_of_call(call);
  if (view::is(object, syntax::construction))
    return names_the_flag(object) ? std::optional(always()) : std::nullopt;
  if (!view::is(object, syntax::name)) return std::nullopt;
  info x = referent_of(child_of(object, part::name));
  return is_variable(x) && !is_parameter(x) ? std::optional(holds(names_flag[x])) : std::nullopt;
}

struct tests {
  assumptions a;                 // each test of the flag inside one expression gives VALUE
  guard needs = always();        // what must hold for all of them to be tests of FLAG
  std::vector<info> sites = {};
};

// The tests of the flag inside the expression `e`, and nothing else in the unit.
consteval tests flag_tests_in(info e, info is_on) {
  tests t;
  if (!e) return t;
  for (info call : nodes_of(syntax::call, e))
    if (auto need = flag_test(call, is_on)) {
      t.a = assume(t.a, call, constant(VALUE));
      t.needs = t.needs && *need;
      t.sites.push_back(call);
    }
  return t;
}

// ---- the switch objects: forms 1 and 2 ---------------------------------------------------------

// What this unit sees of how `x` is initialised. A unit that sees no initialisation says nothing.
consteval void witness(info x, cache &c) {
  info written = view::written_initialiser_of(x);
  if (!is_data_member(x)) {
    for (info d : declarations_of(x))
      if (is_definition(d)) contribute(names_flag[x], names_the_flag(written));
    return;
  }
  for (const view::constructor_view &k : constructors(parent_of(x), c).defined)
    if (!k.delegates) contribute(names_flag[x], names_the_flag(view::initialiser_in(k, x, written)));
}

// The member whose initialiser `test` is part of, if it is one of `gone` (sorted); else null.
consteval info copied_into(info test, const std::vector<info> &gone) {
  info clause = parent_node_of(view::full_expression_of(test));
  if (!view::is(clause, syntax::member_initializer)) return {};
  info m = referent_of(child_of(clause, part::target));
  return std::ranges::binary_search(gone, m) ? m : info{};
}

consteval guard copy_goes(info m, cache &c);

// `gone`: the bools form 3 may remove in this round. A test inside the initialiser of one goes
// with that initialiser, so it is not edited here, and `x` stays unless the bool goes.
consteval void remove_switch_object(info x, info is_on, const std::vector<info> &gone, cache &c) {
  guard go = holds(names_flag[x]) && !holds(blocked[x]) && examined(x);
  edit_options o{.atomic = group_of(x, "remove-flag"), .note = why, .when = go};
  assumptions a;
  std::vector<info> sites, clauses;
  bool ok = true;
  for (info r : references_to(x)) {
    info p = parent_node_of(r);
    if (info test = view::call_on(r, is_on)) {
      if (info m = copied_into(test, gone)) {
        contribute(blocked[x], !copy_goes(m, c));
        continue;
      }
      a = assume(a, test, constant(VALUE));
      sites.push_back(test);
    } else if (view::is(p, syntax::member_initializer) && part_of(r) == part::target) {
      clauses.push_back(p);
    } else {
      report(r, severity::review, "the flag object is used for more than its test; it stays");
      ok = false;
    }
  }
  witness(x, c);
  try {
    if (ok && fold::simplify(sites, a, o)) {
      for (info clause : clauses) remove(clause, o);     // a listed drop: the switch's construction
      for (info d : declarations_of(x)) remove(d, o);
      expect_removed(x, why, {.when = go});
      expect_assumed(a, why, {.when = go});              // the root assumption, for a person to read
      if (is_data_member(x)) {
        std::vector<info> seen;
        view::expect_layout_changed_through(parent_of(x), why, go, seen);
      }
      return;
    }
  } catch (const error &e) {
    if (e.code() != errc::refused) throw;
    report(x, severity::review, "the flag object stays: " + e.message());
  }
  contribute(blocked[x], true);
}

// ---- the bools copied from the flag: form 3 ------------------------------------------------------

// Round 0. A bool member is a candidate if a test of the flag is part of an initialiser of it.
consteval void gather_copies(info is_on) {
  for (info call : calls_to(is_on)) {
    if (!flag_test(call, is_on)) continue;
    info full = view::full_expression_of(call);
    info owner = parent_node_of(full);
    info m = {};
    if (view::is(owner, syntax::member_initializer)) m = referent_of(child_of(owner, part::target));
    else if (view::is(owner, syntax::member_declaration) && part_of(full) == part::initializer) m = entity_of(owner);
    if (m && is_data_member(m)) contribute(copies(), m);
  }
}

// Under what the initialiser `init` is the constant `want`, whatever else is true.
consteval guard gives(info init, bool want, info is_on, assumptions &roots) {
  tests t = flag_tests_in(init, is_on);
  value v = init ? constant_value_of(init, t.a) : value{};
  if (!v || !is_boolean(v) || as_boolean(v) != want || may_have_side_effects(init, t.a)) return never();
  for (info site : t.sites) roots = assume(roots, site, constant(VALUE));
  return t.needs;
}

// The condition, the same in every unit, under which the copy `m` is removed.
consteval guard copy_goes(info m, cache &c) {
  const view::class_view &cls = constructors(parent_of(m), c);
  guard go = !holds(blocked[m]) && examined(m);
  for (info k : cls.declared) go = go && holds(defined[k]);     // a constructor defined nowhere may do anything
  return go && (holds(always_true[m]) || holds(always_false[m]));
}

// Round 1, in every unit that sees the class: its constructors witness, its reads are rewritten.
consteval void remove_copy(info m, info is_on, cache &c) {
  const view::class_view &cls = constructors(parent_of(m), c);
  info written = view::written_initialiser_of(m);
  assumptions roots;
  if (cls.declared.empty() || cls.open) contribute(blocked[m], true);   // an aggregate; or constructors this cannot list
  for (const view::constructor_view &k : cls.defined) {
    contribute(defined[entity_of(k.definition)], true);
    if (k.delegates) continue;                                   // the constructor it delegates to witnesses
    info init = view::initialiser_in(k, m, written);
    contribute(always_true[m], gives(init, true, is_on, roots));
    contribute(always_false[m], gives(init, false, is_on, roots));
  }

  std::vector<info> reads, clauses;
  bool ok = true;
  for (info r : references_to(m)) {
    info p = parent_node_of(r);
    if (view::is(p, syntax::member_initializer) && part_of(r) == part::target) clauses.push_back(p);
    else if (is_expression(p) && access_of(p) == access::read) reads.push_back(p);
    else {
      report(r, severity::review, "written, or it escapes: the member stays");
      ok = false;
    }
  }

  guard goes = copy_goes(m, c);
  group g = group_of(m, "remove-flag");
  try {
    // Two alternatives, one per value; at most one guard holds. Each read is assumed where it is.
    for (bool value_is : {true, false}) {
      guard go = goes && holds(value_is ? always_true[m] : always_false[m]);
      assumptions a;
      for (info read : reads) a = assume(a, read, constant(value_is));
      if (!ok || !fold::simplify(reads, a, {.atomic = g, .note = why, .when = go})) ok = false;
      expect_constant(m, constant(value_is), why, {.when = go});   // derived: the trusted base proves it
    }
    if (ok) {
      edit_options o{.atomic = g, .note = why, .when = goes};
      for (info clause : clauses) remove(clause, o);             // listed drops: the initialisers
      for (info d : declarations_of(m)) remove(d, o);
      expect_removed(m, why, {.when = goes});
      expect_assumed(roots, why, {.when = goes});                // the tests in the initialisers: roots
      std::vector<info> seen;
      view::expect_layout_changed_through(parent_of(m), why, goes, seen);
      return;
    }
  } catch (const error &e) {
    if (e.code() != errc::refused) throw;
    report(m, severity::review, "the member stays: " + e.message());
  }
  contribute(blocked[m], true);
}

}  // namespace

consteval void transform() {
  for (info is_on : lookup(TEST)) {
    if (!is_function(is_on)) continue;
    cache c;
    if (round() == 0) gather_copies(is_on);
    std::vector<info> gone = prior(copies());            // empty in round 0
    std::ranges::sort(gone);

    for (info cls : lookup(SWITCH))
      for (info x : variables_of(cls))
        if (!is_parameter(x)) remove_switch_object(x, is_on, gone, c);
    for (info m : gone) remove_copy(m, is_on, c);
  }
}

// Once per round, after the fold. A second round only if the first found a candidate.
consteval void reduce() {
  if (round() == 0 && folded_size(copies()) != 0) request_round("a bool is initialised from the flag");
}
```

How it meets 07, form by form:

- **Form 1.** `variables_of(Switch)` finds `fast_path`; `witness`
  contributes `true` (its initialiser names the flag); the one
  reference is a test; `simplify` finds the `if` decided, and
  `replace_by_branch` replaces it by `copy(then, part::statements)`
  with `because_decided(condition, a)`. The landing checks pass (the
  `if` is the last statement of the body, so `Renderer r(s)` keeps its
  lifetime; no name of the block occurs outside it). The declaration
  is removed. The result is 07's "after", byte for byte but for the
  block's indentation (§4.8). The root assumption is the one call
  `fast_path.isOn()`, declared under `go`.
- **Form 2.** `resize.cpp` sees no constructor: it contributes nothing
  to `names_flag[fast_path_]` and writes its edit (the `if` is decided
  false and has no `else`: removed) under `go`. `widget.cpp`
  contributes `true`, removes the mem-initialiser (the list lowering
  keeps `: size_(0)`), and writes its own edit. Every observer of
  `widget.h` writes the same removal of the member. The group
  `group_of(fast_path_, "remove-flag")` is one group across the three
  shards. A third unit that takes `&w.fast_path_` contributes
  `blocked`, and nothing of the group applies. A unit that includes
  `widget.h` and fails to parse makes `examined(fast_path_)` false:
  the same.
- **The switch object's own construction is a listed drop, by
  design.** `remove(clause)` and `remove(declaration)` of the switch
  object carry no `.because`: `Switch`'s constructor is a call, the
  transform cannot show it does nothing (it may register the flag),
  and it does not pretend to. The verdict lists those drops for the
  person who knows what the constructor does. (Review 1: revision 1
  dropped them silently.)
- **Form 3.** *Round 0*: `gather_copies` contributes `fast_` to
  `copies()` because a test of the flag is part of one of its
  initialisers; `reduce()` requests a round. *Round 1*, in **every**
  unit that sees `Engine`: `remove_copy` contributes
  `defined[k]` for each constructor it defines, and for each of those
  what the constructor's initialiser of `fast_` gives:
  `always_true[fast_]` under the guard that its tests are tests of the
  flag (`gives`), and `always_false[fast_]` likewise. It then writes
  **two alternatives**, one assuming each read `true` and one `false`,
  each under `copy_goes && holds(always_…)`; at most one applies. Each
  drop carries its claim; `expect_constant(fast_, v)` declares the
  derived assumption for the trusted base to prove; the tests inside
  the initialisers are declared as roots.

**The two counterexamples of review 1 (B3), walked through.**

1. `if (fast_ && other.isOn())`, `other` a `Switch` that is not the
   flag. Revision 1 assumed *every* `isOn()` call in the unit when it
   folded a read of `fast_`. Now the assumptions of an edit are
   exactly its `reads` (sites of `fast_`): `other.isOn()` is not
   assumed by anyone, so `fast_ && other.isOn()` becomes
   `other.isOn()` (the read is neutral under `true`) and the call
   stays. Where tests of the flag are assumed (`flag_tests_in`), each
   call is tested by `flag_test`: a call on `other` qualifies only
   under `holds(names_flag[other])`, a guard that is false unless
   every initialisation of `other`, in every unit, names the flag.
2. `Engine() : fast_(flag.isOn()) {}` here and
   `Engine(int) : fast_(false) {}` in another unit. Revision 1 let the
   unit that saw the first constructor decide. Now the other unit, in
   round 1, contributes `gives(false-literal, true) = never()` to
   `always_true[fast_]`, so `holds(always_true[fast_])` is false; and
   this unit contributes `never()` to `always_false[fast_]`. Neither
   alternative's guard holds: no edit. If the second constructor were
   *declared* and defined in no unit of the database,
   `holds(defined[k])` would be false: no edit. And if the transform
   had this wrong, §9.3 rule 5 has the trusted base prove the same
   thing from its own data before any drop counts as justified.

Review 2 on form 3: a class with a **constructor template** or
**inherited constructors** (`class_view::open`) is blocked, since its
initialisations cannot be listed; `fold::keep_only` falls back to
`static_cast<bool>` only for `&&` and `||` (for a conditional
expression the cast was wrong, and the refusal is now passed on); a
`while` whose condition is decided `true` is never replaced by its
body. What the transform does **not** compute and the trusted base
does (§9.3 rule 5): that every member function and friend of the
class is defined in the database, and that the object is never
reached as bytes. A flag removal that passes the transform's guard
and fails those is applied with its constant **unproved** and its
drops listed, which is the intended division: the transform decides
what to edit, the trusted base decides what verdict it earns.

Review 3 on form 3: the trusted base's proof is now much stricter
than this guard (every instantiated body in every observer, both
directions of byte access, placement new, constant initialisation for
statics). A class whose objects live in a standard container, or are
ever passed as `void *`, will have its flag removed with the constant
**unproved**. That is correct and will be common; the report's reason
and place say what to change.

Limits, stated: a bool initialised by a default member initialiser
alone is found only if that initialiser tests the flag (it is then a
candidate through the member's declaration); an aggregate is blocked
(it can be initialised by position); a public member is safe to remove
only as far as the compilation database reaches (07 §2.3), which the
layout list (§9.4) shows and does not prove; a test that is the
condition of a `while` is left as a literal, not unrolled; any call in
a dropped operand blocks, pure or not, until KS8 (§7.2 rule 4).

### 10.3 Change a signature (07 §6): remove a parameter

```cpp
// L3: remove parameter number INDEX of function FUNCTION (07 §6, "change a signature").
#include <slip/meta.h>
#include <slip/view.h>

using namespace slip;

namespace {
constexpr fact<any_of> blocked{"signature.blocked"};
}

consteval void transform() {
  for (info f : lookup(FUNCTION)) {
    if (!is_function(f) || parameters_of(f).size() <= INDEX) continue;
    guard go = !holds(blocked[f]) && examined(f);
    edit_options o{.atomic = group_of(f, "signature"), .note = "parameter removed", .when = go};
    bool ok = true;
    try {
      for (info d : declarations_of(f)) {
        info p = children_of(d, part::parameters)[INDEX];
        if (!references_to(entity_of(p)).empty()) {
          report(p, severity::review, "the parameter is used");
          ok = false;
        }
        remove(p, o);
      }
      for (info r : references_to(f)) {
        info call = parent_node_of(parent_node_of(r));
        if (!is_call(call) || callee_reference_of(call) != r) {
          report(r, severity::review, "the function is named without being called");
          ok = false;
          continue;
        }
        auto args = arguments_as_written(call);
        if (args.size() <= INDEX) continue;              // a default argument served
        if (may_have_side_effects(args[INDEX])) {
          report(args[INDEX], severity::review, "the argument has a side effect");
          ok = false;
        }
        remove(args[INDEX], o);
      }
    } catch (const error &e) {
      if (e.code() != errc::refused) throw;
      report(f, severity::review, "the signature stays: " + e.message());
      ok = false;
    }
    if (!ok) contribute(blocked[f], true);
    expect_changed(f, "a parameter is removed", {.when = go});
  }
}
```

It composes from the list verbs, the fact pattern and the side-effect
query with nothing new. `expect_changed(f, …)` is version 0's declaration that the function
itself differs. The calls' argument lists are holes and the calls are
not, so each caller's holed digest still has the call's callee in it:
it must be the same function. A function's key holds its parameter
types, so the key changes with the signature. **The rule** (closing
the question revision 2 left to API-D1b; it is a proposal to
`spec/verify.md` §2.2 like the rest of §9): a `changed` entity is
identified, in its users' digests, by **the place of its declaring
name mapped through the edit set**, the way a local is (§9.2 rule 4).
The post-image entity declared at the mapped place is the same entity,
whatever its key became; a caller that still calls it compares equal,
and a caller that now resolves to *another* overload does not. The
function is then the one declared difference. Two rules complete it
(review 3). **Which place:** an entity with several declarations is
identified by the **first declaration in the unit**, mapped; every
other declaration of it must map to a declaration of the same
post-image entity. **No merging** (MF5): identity by place alone
would let `f(int, int)` and `f(int, long)` both become `f(int)`: a
redefinition where one unit sees both, a silent ODR violation where
two units see one each, and the same again when a dependency already
has an `f(int)`. So, as WP-144 does for collisions: **a changed
entity's post-image key must not be the pre-image key of any other
entity, nor the post-image key of another changed entity, in any
observer**; **the post-image key of an entity the run creates
(`declare`) is held to the same rule**. The comparison is across the
run and needs no join of all pairs: each observer probes the `k`
post-image keys against its own key set (WP-144's per-unit sets), and
reduce sorts the `k` keys against each other. A collision is "not
verified: merged", naming both. What it cannot see is a unit outside
the run that declares the colliding entity, so a pass is reported as
"no collision **within the database**".
The library's `change_signature` should refuse earlier, with a fact
over the candidate keys; the trusted base's rule is what holds when
it does not. An argument with any call in
it blocks (§7.2 rule 4). **What it still lacks**, each an exact gap:

| Gap | Why | Where it goes |
|---|---|---|
| the virtual family: an override must change with what it overrides, across units | no query gives the functions a function overrides. With `overrides_of(f)` the join is the pattern above with `group_of(root_of_family)` | package API-Q5 (`overrides_of`, kept at the pin to confirm) |
| pointer-to-function and `std::function` uses | the function is named without being called; the transform reports and blocks. The *type* at the use is now a node (§3.4), so a transform can rewrite `void (*)(int, int)`; deciding which pointer types flow to the function is a dataflow question | L3, with KR13 |
| a forwarding template (`std::forward<Args>(args)...` into the function) | the call is dependent in the pattern; the transform sees instantiations' callees but the argument is a pack expansion, one written node for many arguments | refused at the site today (`category`); a design question for packs, §17 |
| a macro that forwards arguments | tier 2 | refused in version 1 (§4.6); §17 |
| adding a parameter with a default *value computed per call site* | composes: `insert(back_of(call, part::arguments), expression<…>)` | nothing |
| reordering | composes: `reorder(d, part::parameters, order)` and the same on each call, with the side-effect check when arguments are evaluated in a different order | nothing |

## 11. Generality: transforms nobody asked for

Seven transforms unlike 07's and unlike each other: five from
revision 1, and the two with which review 1 broke it (§11.6, §11.7),
whose needs are now in the core by the coordinator's ruling. Each is a
sketch at L3 that was checked for syntax like §10; each says what it
composes from, or the gap.

### 11.1 A statement pattern becomes a call to a helper generated once

Every `log(m); std::abort();` pair becomes `fatal(m);`, and `fatal` is
written once, in a new header, however many units use it.

```cpp
#include <slip/meta.h>
#include <slip/view.h>
using namespace slip;
constexpr fact<any_of> used{"fatal.used"};

consteval void transform() {
  for (info log : lookup("app::log")) for (info abort : lookup("std::abort")) {
    info helper = prospective(parent_of(log), "fatal");
    for (info call : calls_to(log)) {
      info s = parent_node_of(call);
      if (!view::is(s, syntax::expression_statement) || arguments_as_written(call).size() != 1) continue;
      auto all = children_of(parent_node_of(s), part::statements);
      auto at = std::ranges::find(all, s);
      if (at == all.end() || at + 1 == all.end()) continue;
      info next = child_of(at[1], part::operand);            // the expression of the statement after
      if (!is_call(next) || callee_of(next) != abort) continue;
      group g = new_group();
      replace(s, statement<"${fatal}(${message});">(spell(helper), copy(arguments_as_written(call)[0])), {.atomic = g});
      remove(at[1], {.atomic = g});
      require_include(s, "app/fatal.h", {.atomic = g});
      contribute(used(), true);
    }
    create_file("app/fatal.h",
                declaration<"[[noreturn]] inline void ${fatal:name}(const char *${m:name}) { ${log}(${m:name}); ${abort}(); }">(
                    identifier("fatal"), identifier("message"), spell(log), spell(abort)),
                {.when = holds(used())});
    expect_created(helper, "one helper for log-then-abort", {.when = holds(used())});
  }
}
```

**Composes from:** the tree (the next statement is the next element of
`children_of(…, part::statements)`), fragments, `prospective` (the
helper is spelled before it exists, every use is tied to the edit that
declares it, §8.7, and the spelled obligation checks each use against
the created declaration), a whole-run fact, and the
rule that equal claims from many observers are one (every observer
"creates" the same file; one file is created). **The gap:**
`create_file` and `require_include` are reserved by version 0 and not
designed here beyond their signatures; an include is a directive, not
a fragment, and where it goes among the others is a policy of its own.
Package API-G1.

### 11.2 Virtual dispatch becomes `std::variant` and `visit`

A closed hierarchy `Shape { Circle, Square }` with `virtual double
area()` becomes `using Shape = std::variant<Circle, Square>` and
`std::visit`.

**Re-tested after this revision.** Revision 1 said "not expressible"
and named two missing pieces. Both are now core. Piece by piece:

| Step | Written as | Status |
|---|---|---|
| the closed world: which classes derive from `Shape`, in any unit | `contribute(derived[shape], cls)` (a `key_set`) for each `base_specifier` whose `name` refers to `Shape`; a round; `prior(derived[shape])`; `examined(shape)` | composes |
| the alias `using Shape = std::variant<Circle, Square>;` | `declaration<"using ${s:name} = ${alts};">(declare(new_shape), type<"${v:template}<${a:template_arguments}>">(spell(variant), spelled))` | composes (template-id fragments, §5.2 rule 8) |
| `Shape *p` becomes `Shape p`; `const Shape &` stays | `replace(pointer, copy(child_of(pointer, part::inner)))` on the `pointer_declarator` whose declaration's `type` names `Shape` | composes (§3.4), on KR13 for anything but a simple declarator |
| `std::unique_ptr<Shape>` becomes `Shape` | `replace(type_node, copy(argument))` where the type specifier's `template_arguments` has the one element | composes, on KR13 |
| remove `: public Shape`, `virtual`, `override` | list removals on `bases`, on `specifiers` (`virtual`) and on the declarator's `qualifiers` (`override`, §3.4) | composes |
| `p->area()` becomes `std::visit(‹visitor›, p)` | a wrap of the object: `expression<"${visit}(${f}, ${o})">(spell(visit), visitor, copy(object))` | composes |
| the visitor | **a generated struct with one `operator()` per alternative**, each a fragment with a `member` hole filled by the `spell` of that alternative's own function: `declaration<"auto operator()(const ${T:type} &${s:name}) const { return ${s:name}.${m:member}(); }">(spell(circle), identifier("s"), spell(circle_area))`, collected into `declaration<"struct ${v:name} { ${ops:declarations} };">(declare(visitor), ops)`; written once per run by 11.1's pattern | composes: zero strings, no dependent name. Every `area` is a real `spell` with its obligation |
| the proof | `Shape` changes kind (a class becomes an alias); every use changes meaning | `expect_removed(old Shape)`, `expect_created(new_shape)`, `expect_changed` on each rewritten declaration: verification **bounds** the change (nothing outside the declared sites moved) and proves none of it right |

**So: every edit is expressible in version 1.** Revision 2 wrote the
visitor as a generic lambda and concluded that a `dependent_name` hole
was missing; review 2 pointed out that the lambda's `s.area()` is a
dependent call whose spelling could not be checked at all, and that
the struct above needs nothing new. **`dependent_name` stays out of
version 1** (the coordinator's ruling), and this transform no longer
argues for it. What remains is the proof, the honest limit of this
API for any transform that changes what an entity *is*: version 1 can
confine it, not verify it. And, as everywhere, KR13 for written types
beyond simple declarators.

### 11.3 `noexcept` propagated inward to a fixed point

A function may be `noexcept` if it throws nothing and everything it
calls may be. Mutually recursive functions across translation units
must be decided together.

```cpp
#include <slip/meta.h>
using namespace slip;
constexpr fact<all_of> may{"noexcept.may"};      // nothing this function does can throw

consteval void transform() {
  for (info d : nodes_of(syntax::function_declaration)) {
    info f = entity_of(d);
    if (is_noexcept(f)) continue;
    if (is_definition(d)) {
      guard g = nodes_of(syntax::throw_expression, d).empty() ? always() : never();
      for (info call : nodes_of(syntax::call, d)) {
        info callee = callee_of(call);
        g = g && (!callee ? never() : is_noexcept(callee) ? always() : holds(may[callee]));
      }
      contribute(may[f], g);                     // true for me if true for everything I call
    }
    if (!is_editable(extent_of(d))) continue;
    guard go = holds(may[f]) && examined(f);
    insert(back_of(d, part::qualifiers), specifier<"noexcept">(), {.atomic = group_of(f, "noexcept"), .when = go});
    expect_changed(d, "noexcept: nothing it calls can throw", {.when = go});
  }
}
```

**Composes from:** `nodes_of`, `examined(f)`, guard-valued contributions (§8.3: the
greatest fixed point of an `all_of` system is exactly "may, unless
something on the way cannot"), a named group per function so every
declaration changes or none. One map, no round. **The gaps:**
`is_noexcept` (a function property; package API-Q5, with `is_virtual`,
`is_const` and their kind); a fifth fragment kind `specifier` and the
`qualifiers` list of a declarator as an editable list (package API-E7);
and one that matters for correctness: `nodes_of(syntax::call, d)` is
*written* calls. Implicit calls (destructors, conversions,
constructors of temporaries) throw too. The sketch is unsound until a
query gives the calls a function makes as resolved,
`callees_of(function)`; package API-Q5. The verifier would not catch this
(adding a wrong `noexcept` changes no name's meaning), so the package
is a precondition of shipping such a transform, and the document says
so rather than hide it: **`expect_changed` bounds a change, it does
not prove it right.**

### 11.4 A migration driven by a data table

```cpp
#include <slip/meta.h>
using namespace slip;
struct row { std::string_view from, to; };
constexpr row table[] = {
#include "renames.inc"
};

consteval void transform() {
  for (row r : table)
    for (info from : lookup(r.from)) for (info to : lookup(r.to)) {
      if (!is_function(from) || !is_function(to) || parameters_of(from).size() != parameters_of(to).size()) {
        report(severity::error, "the table's row does not name two functions of one arity");
        continue;
      }
      for (info use : references_to(from)) {
        try {
          replace(use, spell(to));
          expect_changed(use, "by the migration table");
        } catch (const error &e) {
          refuse(use, e.message());
        }
      }
    }
}
```

**Composes from** version 0 and `replace(node, …)`. The table is an
ordinary included file of the transform's universe (`-I`), so a
thousand-row migration is data, reviewed as data, and the transform is
twenty lines. A row whose two functions differ in more than name wants
an argument mapping per row (a `consteval` function pointer in the
row): still L3.

### 11.5 Lint and fix, with the user's predicates

```cpp
#include <slip/meta.h>
#include <slip/view.h>
using namespace slip;

// The engine: a rule is a predicate and a fix, both the user's.
template <class Rule> consteval void lint(syntax s, std::string_view name, Rule rule) {
  for (info n : nodes_of(s)) {
    if (!is_editable(extent_of(n)) || !rule.matches(n)) continue;
    try {
      rule.fix(n);
    } catch (const error &e) {
      report(n, severity::review, std::string(name) + ": found, not fixed: " + e.message());
    }
  }
}

struct compare_with_true {            // `x == true` is `x`
  consteval bool matches(info n) const {
    value v = constant_value_of(child_of(n, part::right));
    return operator_of(n) == op::equal && v && is_boolean(v) && as_boolean(v);
  }
  consteval void fix(info n) const { replace(n, copy(child_of(n, part::left)), {.note = "== true"}); }
};

struct else_after_return {            // `if (c) { ...; return x; } else { rest }`: the else is unwrapped
  consteval bool matches(info n) const {
    info then = child_of(n, part::then_branch), other = child_of(n, part::else_branch);
    if (!view::is_block(then) || !view::is_block(other)) return false;
    auto body = children_of(then, part::statements);
    return !body.empty() && view::is(body.back(), syntax::return_statement);
  }
  consteval void fix(info n) const {
    info other = child_of(n, part::else_branch);
    group g = new_group();
    insert(after(n), copy(other, part::statements), {.atomic = g});
    remove(other, {.atomic = g});
  }
};

consteval void transform() {
  lint(syntax::binary, "compare-with-true", compare_with_true{});
  lint(syntax::if_statement, "else-after-return", else_after_return{});
}
```

**Composes from** `nodes_of`, the tree, the verbs and their refusals.
The engine is a dozen lines of L3; a rule is a struct. The second rule
is the reverse of 07's unwrap (an `else` block's statements land after
the `if`) and gets the same landing checks without asking (§4.4).
`remove(other)` of an `else` branch removes the optional part with its
keyword (§4.5 rule 7).

### 11.6 Infer `[[nodiscard]]` (review 1's first counterexample)

A function gets `[[nodiscard]]` when no call anywhere discards its
result and it is never named without being called.

```cpp
#include <slip/meta.h>
#include <slip/view.h>
using namespace slip;
constexpr fact<any_of> ignored{"ignored"};       // some call's result is discarded, or the function escapes

consteval void transform() {
  for (info d : nodes_of(syntax::function_declaration)) {
    info f = entity_of(d);
    for (info r : references_to(f)) {
      info call = parent_node_of(parent_node_of(r));
      bool used = is_call(call) && callee_reference_of(call) == r && access_of(call) != access::discarded;
      if (!used) contribute(ignored[f], true);
    }
    if (!is_editable(extent_of(d))) continue;
    bool has = false;
    for (info a : children_of(d, part::attributes)) has |= identifier_of(a) == "nodiscard";
    if (has) continue;
    guard go = !holds(ignored[f]) && examined(f);
    insert(back_of(d, part::attributes), attribute<"nodiscard">(), {.atomic = group_of(f, "nodiscard"), .when = go});
    expect_changed(d, "nodiscard: no caller ignores the result", {.when = go});
  }
}
```

**Composes from** what review 1 found missing: `part::attributes` on a
declaration, an `attribute<>` fragment, and the list lowering that
knows `[[ ]]` (an existing specifier gains `, nodiscard`; a
declaration with none gets `[[nodiscard]]` before its first
specifier). `access::discarded` is the query; the closed world is a
fact and `examined(f)`. **The gaps:** a call through a pointer or in a
template pattern is not a reference to `f` with a call parent, so the
sketch treats any such use as "ignored" (sound: it adds less). Adding
the attribute changes no name's meaning, so the alignment passes and
proves nothing about the inference: `expect_changed` again bounds and
does not prove.

### 11.7 Hoist a loop bound (review 1's second counterexample)

`for (T i = 0; i < v.size(); ++i)` becomes
`for (T i = 0, e = v.size(); i < e; ++i)`.

```cpp
#include <slip/meta.h>
#include <slip/view.h>
using namespace slip;

// `for (T i = 0; i < v.size(); ++i)` becomes `for (T i = 0, e = v.size(); i < e; ++i)`
// where the loop never writes `v` and never lets it escape.
consteval void transform() {
  for (info loop : nodes_of(syntax::for_statement)) {
    info test = child_of(loop, part::condition), init = child_of(loop, part::init);
    if (!view::is(test, syntax::binary) || !view::is(init, syntax::declaration_statement)) continue;
    info bound = child_of(test, part::right);
    info object = view::object_of_call(bound);
    if (!is_call(bound) || !view::is(object, syntax::name) || !arguments_as_written(bound).empty()) continue;
    info v = referent_of(child_of(object, part::name));

    bool stable = true;
    for (info r : references_within(loop)) {
      if (referent_of(r) != v) continue;
      access how = access_of(parent_node_of(r));
      stable &= how == access::read || (how == access::object_of_call && view::call_on(r, callee_of(bound)));
    }
    if (!stable) continue;

    try {
      info e = prospective(loop, "e");                 // a new local of the loop's own scope
      group g = new_group();
      insert(back_of(child_of(init, part::operand), part::declarators),
             declarator<"${e:name} = ${bound}">(declare(e), copy(bound)), {.atomic = g});
      replace(bound, spell(e), {.atomic = g, .note = "the bound is read once"});
      expect_created(e, "the hoisted bound");
    } catch (const error &x) {
      if (x.code() != errc::refused) throw;
      report(loop, severity::note, "not hoisted: " + x.message());
    }
  }
}
```

**Composes from** the three things review 1 found missing: a **new
local entity** (`prospective(loop, "e")`), declared by one edit
(`declare(e)` in a `declarator<>` fragment appended to the
init-statement's `declarators`) and **named from a second edit**
(`replace(bound, spell(e))`); the two are tied (§8.7 rule 2), and H1
refuses if `e` occurs anywhere in the loop. Verification: the two
edits are two sites; everything else in the function is aligned, so a
use of some outer `e` in the body would be a finding even if H1 had
missed it; the new declarator's initialiser is a carried copy of the
bound; `spell(e)` has its obligation against the created entity; the
hole at the bound has the bound's type, so the declarator's type (`T`,
the loop variable's) converting `v.size()` is a **finding** when
`T` is not the bound's type. That is right: the sketch as written is
only correct for matching types, and a careful version declares the
bound on its own line with `auto`, which is `insert(before(loop),
declaration<"auto ${e:name} = ${b};">(…))` and a `prospective` of the
enclosing sequence. **The gap:** "the loop never changes `v.size()`"
is the transform's claim (`access_of` over the references in the
loop, one step: a call that takes `v` by reference blocks). It is not
proved; the drop is the repeated evaluation, listed.

### 11.8 What the seven say

| Transform | Verdict | Missing |
|---|---|---|
| 11.1 pattern to shared helper | composes | files and includes (G1) |
| 11.2 virtual to variant | composes (a generated visitor struct); the proof only bounds | KR13 for general written types |
| 11.3 `noexcept` fixed point | composes, unsound until | callees as resolved, function properties (Q5) |
| 11.4 table-driven | composes | nothing |
| 11.5 lint and fix | composes | nothing |
| 11.6 `[[nodiscard]]` | composes | nothing; KR11 for attribute extents |
| 11.7 hoist a bound | composes | nothing in the API; the loop-invariance claim is the transform's |

Review 2 added an eighth, a `bool` parameter turned into an
`enum class` with its call sites' literals renamed. It composed with
zero strings and found four gaps, closed in this revision as far as
they can be: a prospective entity inside a prospective scope (§8.7,
allowed); the literal replaced by an lvalue name refused by map's
type check (§4.3, fixed: a scalar prvalue place takes either); no
justification for a literal replaced by a name of *another* type
(§7.3 rule 4: deliberately none; `because_same_value` covers the
same-type case); and the callers' digests when a function's type
changes (§10.3, decided).

Nothing needed a primitive named after the transform, and review 1's
two transforms needed **four additions to the core, all nouns**: a
local as a prospective entity, declarators, attributes, written types.
The verb set held; the node set did not, and §3.4 is the correction.
The pattern to expect for the next unimagined transform is the same:
a part of the written program that is not yet a node. The remedy is
additive each time (a `syntax`, a `part`, a hole kind) and §12 says
who can add it.

## 12. The extension path

**Without a host change**, a user or an L2 author can add:

- a named shape or a matcher: a function over `syntax_of`, `part_of`,
  `child_of` (`view.h` is sixty lines of these);
- an algorithm over the tree: `fold.h`'s `simplify` is one; a pattern
  matcher with captures is another (a `consteval` function returning a
  struct of `info`);
- a new composite edit: any combination of the verbs under one
  group, with its own fallbacks on `refused`;
- a cross-unit protocol: facts, guard-valued contributions, named
  groups, a round;
- new code of any shape the seven fragment kinds parse;
- a new entity of the subject and every use of it (`prospective`);
- a policy the host refused to choose: which simplifications, which
  qualification style where the rules allow two, what to do on a
  refusal.

These ship as headers. Slip's own L2 (`<slip/view.h>`, `<slip/fold.h>`,
`<slip/refactor.h>`) is versioned with the release and specified by
its tests only; a user's L2 is theirs.

**Only the host (L0 and L1) can add:** a fact about the subject the
tree does not expose (a new query); a new `syntax`, `part`, `access`
or `refusal` value (the enumerations are open: adding one breaks no
conforming transform); a check that must not be skippable; a new fold;
a new category or hole kind; anything the trusted base must know (a
new declared change, a new kind of justification); a new **node
sort**, which is what §11.8 predicts will be asked for most.

**The escape hatch's backlog.** `text`, `cat` and `copy(range)` are
counted (§5.1). The loop is:

1. Every run reports `raw-code` per transform, with the sites.
   `cargo xtask` gathers the counts of Slip's own L2 and examples;
   they must be zero (a test).
2. A non-zero count in a user's transform is a gap. Each distinct use
   is filed with its smallest example in a backlog table of
   `spec/api.md` (as 01 §6 has it; "wrap" was its first entry and is
   closed by §4.7).
3. A backlog entry is closed in one of three ways, in this order of
   preference: it is shown to be writable with what exists (an L2
   function is added, with a test); a hole kind, a category or a
   `syntax`/`part` value is added (additive, a raised feature macro);
   a new query or verb is designed (`spec/api.md` §8.3: a declaration,
   an operation, a section, a conformance test, a macro; provisional
   first, §8.4).
4. Nothing is closed by making `raw` code more convenient.

## 13. Scale and cost

`n` is the nodes of a unit, `r` its written references (large LLVM
units: hundreds of thousands), `k` the sizes named per row. "Host
call" is one crossing of the evaluator boundary; the evaluator is the
slow side, so **the rule is: per-reference work must be possible in
one host call, and per-site work must be proportional to what the
transform touches**.

### 13.1 Map, per observer

| Function | Cost | Notes |
|---|---|---|
| the parent map | O(n), once, lazily, on the first tree query | one walk with an explicit stack; shared by every tree query and by `access_of` |
| `syntax_of`, `operator_of`, `parent_node_of`, `part_of`, `child_of` | O(1) | |
| `children_of` | O(children) | |
| `nodes_of(s, within)` | O(result) after an index by syntax built with the parent map | without `within`: a slice; with it: a range of the pre-order numbering |
| `references_into`, `references_within`, `variables_of` | O(result) | one pass over the reference table, O(r), the first time each index is asked for |
| `how_found`, `is_dependency`, `type_entity_of`, `template_of` | O(1) | |
| `constant_value_of(e)` | the evaluator's cost on `e` | memoised per node |
| `constant_value_of(e, a)` | O(size of `e`) plus the evaluator on assumption-free subtrees | memoised per (node, assumptions); `assumptions` is hash-consed, so `fold.h`'s top-down walk is linear in the expression, not quadratic |
| `may_have_side_effects` | O(size of Kiln's full subtree of `e`) | memoised as above |
| the snapshot of §7.2 rule 7 | O(1) per run with KS5's overlay; a copy of the touched tables without it | taken lazily, on the first query that could instantiate |
| `access_of` | O(1) | |
| `replace`, `remove`, `insert` on a node | O(1) plus the checks | the directive and separator checks are O(tokens of the element's separators) |
| landing checks | O(tokens of `S`) per landing | an index of identifier tokens per compound, built on the first landing in it: a compound with many unwraps is scanned once |
| a list's view (§4.5) | O(elements), once per (observer, list) with a claim | a statement sequence's view is two neighbours |
| `reopen` | O(1) plus the view of the block's members | |
| `insert_using_directive` | O(identifier tokens after the position in its scope), once per (observer, position) | a sorted set of atoms; the same set serves every directive at the position |
| `because_*`, attached to an edit | the host's fold and side-effect walk, both memoised | no extra evaluation when `fold.h` has just asked the same questions |
| `reorder` | O(k) for a list of `k` | |
| `spell` at a place | O(depth of the qualifier) per valuation, at most four | |
| `requalify(span)` | **one host call**, O(k × depth) for `k` references | the loop it replaces is `2k` to `4k` host calls: at 300 000 references and a microsecond per call that is a second per unit per pass, which is the whole budget of a unit |
| `contribute`, `holds`, guard operators | O(1) amortised | guards and keys are hash-consed |
| a fragment | O(text) once per distinct text (the parse at load), then O(holes) per use | |
| node digests for copies | O(size of the copied subtree), memoised bottom-up | nested copies share work: digesting a function after digesting its blocks costs the function's own nodes |
| **the spine** of §9.2, per entity with a structural claim | O(sites × depth × log fan-out) digests stored (a balanced Merkle tree over each node's children bounds fan-out); computing them is one bottom-up digest of the entity, O(its nodes), shared with the node digests above. Content-addressed: stored once per shard, collapsed across shards like equal claims, so a header's spine exists once however many observers include it | typical: depth 10, four sibling pairs per level, 64 bytes (tree digest and authentication hash): about 2.6 kB per site; an entity whose spines would exceed its whole tree stores the tree. Revision 3's figure was 1.3 kB per site before paths in one entity share their upper part. A flag removal with 10 000 sites stores about 10 MB in the whole run, not per observer. Plus, in every shard, 64 bytes (the two roots) per entity of a file that has a site and 32 bytes per spine key; the spine's body is in one shard (§9.2). `requalify`, `spell` and `identifier` edits store **none** (no hole), so the migration's 10⁷ references add nothing here |

**Never quadratic**, each with the structure that prevents it:

- removing `k` of `m` list elements: lowered once per list in reduce,
  O(m), not `k` separate range computations each scanning the list;
- `within`/ancestor tests: pre-order intervals from the parent map
  make them O(1) in the host; the L2 `view::within` climbs (O(depth))
  and is fine for a few sites, and `fold.h` uses a sorted set with
  O(depth log d). An L1 `contains(a, b)` is the first addition if a
  transform does this per reference;
- guards: a conjunction built in a loop is one n-ary node, not a chain
  re-hashed at each step;
- the decision lists of `requalify`: a bounded number of entries per
  reference (four, times two where R5 or a directive's guard
  applies); R5's destination set is a hash lookup;
- the alignment: the holed digest is one pass over an edited entity,
  not one per site; a function with a hundred sites is hashed once;
- `prior(key_set)`: a probe per member that the unit's key filter
  lets through, not a scan of the set per unit;
- carried-code obligations: one per copy piece per observer; node
  digests are memoised, so a copy inside a copy is not re-digested.

### 13.2 Reduce

| Step | Cost |
|---|---|
| fold facts | streaming by key, external sort as shards are today; memory bounded by one key's distinct contributions |
| solve guard-valued contributions (§8.3) | linear in distinct contributions (one SCC pass). The dependency graph is in memory: **this is the one new structure in reduce whose size is the run's, not a shard's.** Budgeted and counted; a transform that contributes a guard per reference will hit the budget, and the answer is a coarser key |
| evaluate guards | one evaluation per distinct guard node (memoised over the DAG) |
| resolve decision lists | O(1) per spelled piece |
| list lowering | O(m log m) per list with a claim |
| list views | compared per list with claims from more than one observer: O(elements) |
| directive claims (§6.4) | per position: the union of the observers' identifier sets against the destination set, O(identifiers) |
| the `reduce` entry | one evaluation; it reads folded values and sizes, never a key list |
| a round | one more map over every observer, less what memoisation saves |
| **the derived-assumption round** (form 3) | exactly one extra map, and only when round 0 found a candidate. In round 1 a unit does work only for candidates whose class it sees (`prior(copies())`); a unit that sees none re-runs the transform's round-0 part from its memo. So the cost is one more parse-free evaluation per unit when traces are kept (M5), one more parse when they are not |

### 13.3 Verify, added by §9

| Step | Cost |
|---|---|
| holed digest, post-image | one pass over each entity with a site, in each observer |
| holed digest, pre-image | from the spine: O(sites × depth × log fan-out) hashes, after the cross-check of the spine's root against the stored tree digest (one more recomputation of the same size); a re-parse of the pre-image only for an observer with no spine for an edited entity |
| the copy ledger | each edited file rebuilt from its pre-image and the edit set and compared with the overlay: O(file bytes), once per file, not per observer. Then a sort of the copy pieces by source place and an interval count for multiplicity with containment: O(c log c) for `c` copies in the unit |
| the scans of §9.3 rule 5 | references to `x` and the banned conversions and placement news, over every instantiated body of every observer: one pass over trees map already walks for digests; the per-class result is a fact folded across the run. No extra parse |
| specialisations of a templated entity with a site | one spine per (specialisation, entity), content-addressed; bounded by `verify.specialisation_budget` per site (default 256), `unaligned` past it |
| typed claims | one evaluation of the trusted base's checker per claim per observer; needs the pre-image tree of the units that hold claims (re-parse, or stored by the trusted base's code in map: V2 decides) |
| derived constants | per constant: a streamed fold over the observers' records of constructors and references of one class. The records are gathered only for classes named in `Declared.constants`, so verify needs **one more pass over the pre-image of the units that see those classes**. For a flag removal that is the same set of units round 1 worked on |
| layout | the masked comparison is the existing digest comparison with fields left out: no extra pass |

### 13.4 Memoisation across observers (KS1, KS2, M5)

Version 0's rule stands: an evaluation is a pure function of the
transform, its options and the answers the host gave, so a trace of
(question, answer) pairs can stand for it. What version 1 **allows**:

- every new query's answer is stated in stable terms (entity keys,
  places as file and offsets, bytes, numbers, enumerators), never a
  handle's number, so two observers' answers can be compared;
- a per-declaration memo: if the transform's work on a header's
  declaration asked only questions whose answers are equal in another
  observer, its effects there are the same. The tree queries are local
  to a declaration by construction, which is what makes this likely to
  hit;
- `prior` facts are questions like any other (§8.6 rule 4).

What it **forbids**:

- reading a fact of the current round in map (the answer would depend
  on the schedule);
- any query whose answer depends on the order of evaluation or on
  another observer (there is none; a conformance test evaluates a
  transform under two orders of observers and compares the shards);
- handle numbers in effects. `operator<=>` on `info` (new in version
  1, for sorted sets in L2) orders by the order in which this
  evaluation first received each handle, which is a function of the
  transform's own questions; it must never reach an effect, and a
  transform that reports "the smaller handle" has a deterministic and
  meaningless message.

Entries that take arguments (so a transform could be evaluated per
declaration and memoised at that grain) need KS2 to grow, and are §17.

## 14. Stability

1. **`inline namespace v0` stays.** Version 1 adds names, enumerators,
   members of extensible structures and overloads. No name is removed,
   no signature changes, no documented result changes except coverage
   that version 0 says grows. `spec/api.md` §8.1 rule 4 reserves `v1`
   for a change that cannot keep those promises; there is none, and a
   second namespace would make every L2 header choose. "Version 1" is
   the API level: `__slip_lib_meta` becomes `202612L`.
2. **A feature macro per package**, defined when the feature is
   present: `__slip_lib_meta_tree`, `_clauses`, `_constructions`,
   `_values`, `_assumptions`, `_access`, `_fragments`, `_node_edits`,
   `_list_edits`, `_stances`, `_requalify`, `_facts`, `_guards`,
   `_named_groups`, `_rounds`, `_declared_shapes`, `_layout`,
   `_written_types`, `_attributes`, `_prospective`, `_reopen`,
   `_using_directive`, `_justifications`, `_existing`. A
   transform states its needs with `#if` and `#error`, as today.
3. **What changes for an existing version 0 transform: nothing it can
   observe, with three things to know.**

   | Change | Why it is not a break |
   |---|---|
   | `calls_to(constructor)` returns constructions | `spec/api.md` §6.7 rule 2 says coverage grows; announced by `__slip_lib_meta_constructions` |
   | `spell` under a declared relocation gives a decision list | a version 0 transform cannot declare a relocation; without one, `spell` is unchanged |
   | `keep` and `refuse` exist as functions; `error::why()` | additive |
   | names reserved by `spec/api.md` §14 become functions | they were reserved for this |

   A version 0 transform that defined its own `slip::remove` was
   already ill-formed. One that defines `::reduce` gets
   `entry-reserved` today and an entry point after package API-F5: the
   only silent-looking change, and it is from an error to a meaning.
4. **Newly reserved**: `contains`, `callees_of`, `overrides_of`,
   `residual_of`, `min_of`, `max_of`, `tokens_of`, `types_of`,
   `dependent_name`, `macro`, `because_pure`, `prior_keys`, `find`,
   `keys_of` (the last three were in revision 1 and are withdrawn).
5. **Provisional** (`spec/api.md` §8.4), each with its reason:

   | Names | Why |
   |---|---|
   | the seven fragment templates, the hole syntax and hole kinds | may gain a token-sequence literal spelling (KS4) |
   | `justification`, `because_neutral`, `because_decided`, `because_constant`, `because_same_value` | the claim kinds are the trusted base's to grow |
   | `edit_options::order` | the one ordering a transform states; use will show whether a position needs more |
   | `expect_constant` | the one derived assumption version 1 can prove; others will want other shapes |
   | `reopen`, `insert_using_directive` | new verbs with reduce-time meaning; M4 is their first real use |
   | the written-type syntaxes and parts | their coverage depends on KR13 |
   | `access` and its values | use will show which distinctions matter; it is open either way |
   | `assumptions`, `assume`, `expect_assumed` | stage 2 of §9 may want the assumption named differently |
   | `reduce` entry, `round`, `request_round`, `prior`, `folded`, `folded_size` | the least exercised part; §8.6 is a first shape |
   | `examined`, `examined_everywhere` | the scope rule rests on the plan's include record |
   | guard-valued `contribute` | powerful and new; its error cases need use |
   | `expect_layout_changed` | §9.4's policy is a proposal to the trusted base |
   | `requalify(span)` and every bulk form | the element-wise meaning is stable; the bulk signature may change with spans of other things |
   | `variables_of`, `references_into`, `references_within` | cost-motivated; a general selector may replace them |

   The verbs on nodes, the tree queries, `value`, `constant_value_of`,
   facts with boolean contributions, `holds`, `group_of` and the
   declared changes other than layout are intended to be stable.
6. The `syntax`, `part`, `op`, `access`, `refusal` and `category`
   enumerations are open: a transform must have a default for values
   it does not know (`other_statement` is not "everything else").

## 15. Requests to Kiln (drafts)

For the coordinator to send; in the form of [05](05-kiln-interface.md)
§3. The Kiln agent cannot read Slip's repository, so each is written to
stand alone. "Today" is Kiln at `040bc36bf`. Nothing in version 1
*waits* for a request: each has an interim at the pin (§7.5) that is
exact, silent or a refusal, never unsound. The requests remove the
silences and the refusals.

| Id | Request | Today | Size |
|---|---|---|---|
| KS5 | **Evaluating a subject expression after the unit is finished: the contract. Send first.** A documented, supported way to call the constant evaluator on an expression node of a finished unit, any number of times, from the thread that owns the unit. Four things: (1) what state must be retained; (2) **evaluation that is not manifestly constant-evaluated**: a mode in which `std::is_constant_evaluated()` is `false` and `if consteval` takes its `else`, because Slip asks "what value does this have at run time", and the mode of a nested `constexpr` variable's initialiser stays its own; (3) **isolation**: evaluation can instantiate templates and define implicit members, and Slip must be able to keep those out of every table it lists (entities, written references, specialisation lists) so that a query's answer never depends on which evaluations ran before it. Either evaluation does not add to those tables, or Kiln states which tables can grow and offers a mark-and-truncate or an overlay; (4) a failed evaluation leaves the state usable. Results as values Slip can read: boolean, integer with its type, string, and an opaque comparable token for the rest. | `Sema::eval_const`, `try_fold`, `fold_rvalue` are public and need a live `Sema`. Nothing says what a caller may rely on after the unit is done; evaluation can instantiate, and what it instantiates becomes visible. | S for the contract and the mode; M for isolation |
| KS6 | **Evaluation with overrides, with run-time semantics.** The same entry, given a map from expression nodes to constant values: when the evaluator reaches a mapped node it yields the value and does not evaluate the node or anything under it. Required semantics, each of which Slip's trusted base depends on: (a) the non-manifestly-constant mode of KS5: `is_constant_evaluated()` and `if consteval` are **never** folded to their compile-time answer; (b) short-circuit only for the **built-in** `&&`, `\|\|` and `?:`: an overloaded `operator&&` or `operator\|\|` is a call, both operands are evaluated, and Slip must be able to tell which it was from the node; (c) the entry reports, with the value, **which sub-expressions were not evaluated** (or offers a query for one), so that "this operand is never evaluated when that one is `false`" is the evaluator's statement and not Slip's inference; (d) a node mapped to a value of the wrong type is an error of the call; (e) no effect on any table, as KS5. | No hook. Slip's interim folds `!`, built-in `&&`, `\|\|`, `?:`, `==`, `!=` structurally and calls the plain fold on override-free subtrees. | M |
| KR10 | **Statement extents.** For every statement node, the token range it occupies as written: first token to last token, the terminating `;` included where the grammar has one; for a compound, both braces (exists). Under the same contract as the expression extents of `spec/ast.md` §21: exact or none, never approximate; a statement produced by a macro expansion reports expanded-token positions that Slip maps as it does for expressions. | A statement has `loc` (its keyword or first token) and child links. A compound has its braces. No end, no `;`. | M |
| KR11 | **Clause extents.** Token ranges, under the same contract, for: each mem-initialiser (target name to closing bracket) and the `:` that introduces the list; each base-specifier (with `virtual`, access and attributes) and the `:` of the base clause; each written template argument of a template-id, with the `<` and `>`; each lambda capture including simple captures and the capture-default; each `catch` handler; **each attribute, each attribute-specifier's `[[` and `]]`, and which declaration or statement it appertains to**. The separators need no table: Slip finds the comma between two element extents. | Mem-initialisers have a target, a written index and one location. Init-captures have declaration extents; simple captures do not. Base-specifiers, template arguments and attributes have no ranges. | M |
| KR12 | **Lookup records for operators and implicit lookups.** A row in the written-reference table (or a sibling table with the same fields: how found, the scope or using-directive it was found through, the ADL associated set of §18.7) for every name the *compiler* looked up on the program's behalf with no written name: an overloaded operator in an expression (`a + b`, `a << b`, `a == b`, `a[b]`, `a()`, `a->`), including rewritten comparison candidates and the reversed form; `begin` and `end` of a range-based `for` (member or ADL, and which); `get` and `tuple_size`/`tuple_element` of a structured binding; a literal operator; `operator co_await`; `operator new`/`delete` selected for a `new`-expression. Keyed by the expression or statement node, since there is no name token. Slip's need: after a namespace is renamed, decide whether the same function is still found, by the same rule it applies to written unqualified names. | The resolved callee of an operator node is recorded; how it was found, and the associated set, are not. Range-`for` and structured bindings record their resolved functions only. | M |
| KR13 | **Locations of types as written.** For every type written in a declaration, a cast, a `new`, `sizeof`, an alias, a template argument and a trailing return type: the token range of the type-specifier (with its cv-qualifiers), and for each declarator operator (pointer, reference, pointer-to-member, array with its bound, function with its parameter list, cv-qualifiers and ref-qualifier) its own range and its nesting, so that a tool can address "the `*` of `Shape *p`" and "the argument of `unique_ptr<Shape>`". `decltype(…)` and `auto` are specifiers with ranges. Same contract: exact or none. This is the type-location layer other front ends have; Slip needs the ranges and the nesting, not a second type representation. | A named type has a written-reference row (its name and template-argument list). Declarators have a declaration extent and a name location. Nothing else of a written type has a location. | L |
| KS8 | **A public side-effect query**, to answer `true` less often. `has_side_effects(expression)` as a public, specified function: false only when evaluating the expression can write no object, call no function whose body is not visible and proven effect-free, throw nothing and read no volatile; with KS6's overrides as an optional argument (a mapped node has no effect and is not looked into). `true` is always a permitted answer and `false` is a promise. Slip ships its own conservative walk (every call is an effect) and does not wait for this. | `has_side_effects` exists and is `pub(crate)`; its contract is the evaluator's internal need, not this one. | S to expose, M if the contract differs |
| KS9 | **Extents of instantiated nodes: a sentence of contract and a test, no new code.** `spec/ast.md` should state, for instantiations, what the implementation does: (1) a non-dependent expression of a pattern is the same node in every specialisation; (2) a node rebuilt by substitution takes the `loc` and `end_loc` of the pattern node it was made from, so the range computed from them is the pattern node's; (3) wrapper and nothing-written kinds are marked as §21.2 marks them. And one conformance test that instantiates a template three ways and compares ranges with the pattern's. Slip's trusted base locates edit sites in specialisations by these ranges (08 §9.2). | Holds at the pin (checked by Slip's review 4: `templ/subst/exprs.rs` 47 to 71 and 421 to 423, `stmts.rs` 22); not stated in the specification | S (text and a test) |

Order of need: **KS5** (a contract; V1 is cut only after it is sent,
and the snapshot rule of §7.2 rule 7 is what Slip does until it is
answered); KR10 and KR11 (every list and statement edit is
exact-or-refused without them, and the interim derivation refuses
more than it should); KR12 (the migration's operator refusals); KS6
(form 3 beyond boolean shapes; the trusted base's evaluator); KR13
(written types beyond named specifiers); KS8; **KS9** (text and a test for what
already holds; API-D1b relies on it).

Withdrawn: **KS7** (listing a template's specialisations): review 1
found `TemplateTables::specs_of` at the pin, and class-type template
arguments work there.

One defect to report with the batch, not a request: Kiln's
`spec/ast.md` promises a `ParentMap` that the crate does not have.
Slip builds its own and needs nothing; the specification should say
what is true.

Not requested for version 1, listed so the Kiln agent can plan (§17):
lookup at a point; evaluation entries with arguments; layout values
with provenance in the digest fields; the preprocessing record as
nodes.
## 16. The package plan

For the coordinator to cut WP files from. Conventions:

- Every package brings its own spec text (`spec/api.md` section, and
  `spec/edits.md`, `spec/model.md` or `spec/verify.md` where named),
  its feature macro (§14), its L0 operations and, where it adds to a
  shard or an edit set, **its own new section** of the model (a
  payload is never changed in place). The coordinator assigns
  operation numbers and section identifiers when cutting, so that
  parallel packages do not collide.
- **Tests** are conformance cases under `tests/transform/api/<name>/`
  in the WP-090 format, or pipeline cases under
  `tests/transform/<area>/<name>/` (`spec/harness.md` §6.2), by the
  names given. A package may add cases; it may not drop one.
- **Mutations** are changes to the implementation that at least one of
  the package's tests must fail on. They are the minimum.
- **STOP** conditions: the implementer stops, writes down what was
  found and returns, instead of working round it.
- **Cost** is a guide for the reviewer, against the harness counters
  on the M4 corpus's largest unit unless said otherwise.
- **TB** marks the trusted base (digest, verify, `Declared`, and code
  the trusted base calls or must agree with): extra review, and the
  full gate with the verification suite.
- **Cut now** marks a package the coordinator can cut as soon as this
  revision is accepted: it needs nothing unmerged and nothing in it is
  still open in this document.
- Common STOP for every package: a check cannot be made exact (then
  it must refuse, and the refusal is the deliverable); a Kiln defect
  (report it, do not work round it); any need to change a payload that
  another section already has.

Sizes: S is under a day of an implementer, M one to three, L more, by
the measure of the packages so far.

### 16.1 The order, merged with design 09

**Ids.** Every package of this document has the prefix **`API-`**;
design [09](09-namespace-migration.md)'s have `M4-`. The two lists
are one plan (where an older section of this document still writes a
bare id, it means the `API-` package): 09 §17.1 says who owns each shared piece, and the
packages here that touch one **bind it, add the API on top, or lower
to its format; none implements it again**:

| Shared piece | Owner (09) | What the API package does |
|---|---|---|
| the insertion format in `spec/edits.md`, with reduce, apply and the overlay | M4-F1 | **API-E2b** (`insert`, positions) and **API-E8** (`reopen`) lower to it; API-E2b adds the order key and content key of §4.5 rule 4 as fields of that format, not a second format |
| the facts section, blobs, the fold engine, the basis | M4-F2 | **API-F1** is the API's contributions on top: a transform's facts are more rows in the same section, folded by the same engine. API-F2 and API-F3 build on API-F1 |
| rounds and the store | M4-C1 | **API-F5** is the `reduce` entry and `prior` on top |
| the rule engine (09 §6, §7) | M4-R1a, M4-R1b, M4-R2, M4-R4, M4-R6 | **API-R1b**, **API-R1c** and **API-R2** bind it as host calls (`spell`, `requalify`, `insert_using_directive`): no second implementation, and their tests are 09's fixtures run through the API |
| the declared writer | M4-V1 | **API-R1a**'s `expect_relocated`, `expect_kept`, `expect_existing` call it |
| the wrap and header-copy routine | M4-M1b | **API-E8** calls it |
| the fixtures and the equality test | M4-H1a to H1c, M4-EQ | **API-L2** is tested against them |

**The waves.** A package starts when what it needs has merged; the
table is the earliest wave of each, with 09's waves beside it (an
`M4-` package of wave `n` is available to an `API-` package of wave
`n + 1`). Six seats across both lists: a wave wider than the seats is
spread by the coordinator, critical path first (09 §17.2). 45 API
packages.

| Wave | API packages | 09's packages in the same wave |
|---|---|---|
| 1 | API-T1, API-V1, API-C2, API-E5, API-D1a (TB), API-D4a (TB) | M4-F1, M4-F2, M4-R3a, M4-H1a, M4-H1b, M4-VD, M4-V4 |
| 2 | API-T2, API-T3, API-Q1 (TB), API-V2, API-V3, API-C1, API-F1, API-Q5 | M4-S0, M4-M1a, M4-M1b, M4-R1a, M4-R1b, M4-V1, M4-V2, M4-V3 |
| 3 | API-C3, API-E1, API-F2, API-T4 | M4-C1, M4-R2, M4-R4, M4-R5, M4-R6, M4-P1, M4-H1c |
| 4 | API-E2a, API-E4, API-F3, API-F4, API-F5, API-R1a (TB), API-D1b (TB), API-V4, API-C5 | M4-H2, M4-G1, M4-SC1, M4-H3, M4-EQ |
| 5 | API-E2b, API-E2c, API-E6, API-R1b, API-E8, API-D1c (TB) |  |
| 6 | API-E3, API-E7, API-R1c, API-R2, API-D4b (TB), API-C4 |  |
| 7 | API-D2 (TB), API-G1, API-L2, API-P1 |  |
| 8 | API-D3 (TB), API-L1 |  |

**Wave 1 is cut** (2026-11-28), as work packages: API-T1 =
[WP-181](../wp/WP-181.md), API-C2 = [WP-182](../wp/WP-182.md), API-E5 =
[WP-183](../wp/WP-183.md), API-V1 = [WP-184](../wp/WP-184.md), API-D1a
= [WP-185](../wp/WP-185.md), API-D4a = [WP-186](../wp/WP-186.md). 09's
wave 1 is WP-174 to WP-180 (M4-F1 = 174, F2 = 175, R3a = 176, H1a =
177, H1b = 178, VD = 179, V4 = 180). API-D1b, API-D1c and API-D4b
were released by the coordinator after reading revision 5.

**Wave 2 is cut** (2026-11-28), as work packages: API-T2 =
[WP-198](../wp/WP-198.md), API-T3 = [WP-199](../wp/WP-199.md), API-Q1
= [WP-200](../wp/WP-200.md), API-V2 = [WP-201](../wp/WP-201.md),
API-V3 = [WP-202](../wp/WP-202.md), API-C1 = [WP-203](../wp/WP-203.md),
API-F1 = [WP-204](../wp/WP-204.md), API-Q5 = [WP-205](../wp/WP-205.md).
09's wave 2 is WP-192 to WP-197 (M4-S0 = 192, M1a = 193, M1b = 194,
R1a = 195, R1b = 196, V1 = 197); M4-V2a-0, V3, V2a and V2b were cut
before it (WP-187 to WP-190). Each wave-2 package's operations are a
block of 32 from 256, in this order (API-T2 256 to 287, … API-Q5 480
to 511), fixed by the block.

The coordinator's rulings on the cut (2026-11-28):
- The proposed feature macros are accepted: `__slip_lib_meta_statements` (T2), `__slip_lib_meta_entities` and `__slip_lib_meta_constructions` (Q1), `__slip_lib_meta_categories` (C1) and `__slip_lib_meta_functions` (Q5). Each package adds its own macro to §14's list.
- C1's counter is `api.c1.raw_code`. The run output's label stays `raw-code`, as above.
- Handle tags 7–15 and operations 85–255 are left for wave 1. Fact kinds and `Reason` values follow the blocks the WPs name.
- **WP-204 (API-F1) is held.** A transform run has no `MigrateRule`, and section 40's payload needs one. The facts' layout for a transform (where the folded output goes, and per-file blobs against facts keyed by entity or run) is ruled first; SHRD 45 and EDTS 4 are reserved for it.

**Released and held** (the coordinator's ruling on review 4). Wave 1
is cut when this document merges: **API-T1, API-C2, API-E5**; **API-V1** when KS5 has
been sent (it has a STOP for the non-manifest mode); **API-D1a** (with
review 4's MF3, the ties and the insertion rule in its scope) and
**API-D4a** (the trusted base's checker for typed claims and root
assumptions, which needs nothing: its evaluator is the second of the
two of §9.3; what needed the site classes has moved to API-D4b).
**Held until the coordinator has read this revision's §9**: API-D1b, API-D1c,
API-D4b, and the spec changes of §9.5 that are theirs. **API-F1** moved from
wave 1 to wave 2: it sits on M4-F2's section and engine.

**API-E2a is large** (views, claims, `list_differs` and the removal
lowering for fourteen list kinds). Review 2 suggests splitting it and
the coordinator may when cutting: API-E2a-i, list views and claims in the
shard with the comparison of views (no lowering; needs API-E1, API-T2, API-T3);
API-E2a-ii, the lowering of removals (needs API-E2a-i, API-F2). The tests divide
along the same line (`list-view-*` and `list-observer-*` to the
first).

**The M4 milestone** is 09's plan. What it needs from this list is
only what makes the API-L2 library, for M4-EQ: API-T1, API-T2, API-T3, API-Q1, API-V1, API-C1, API-E1, API-E2a, API-F1, API-F2, API-R1a, API-R1b, API-R1c, API-R2, API-E8, API-L2. No `D` package:
a migration makes no hole (§9.2 rule 1: `requalify`, `spell` and
`identifier` edits, a wrap's insertions and a paired directive's are
not sites). The native path of 09 needs none of the API packages.

The acceptance test of this design is API-L1 and API-L2 passing with a
`raw-code` count of zero. The Kiln requests can land at any time: each
has a package that swaps the interim for it (noted where).

### 16.2 The packages

**API-T1 ([WP-181](../wp/WP-181.md)). The written tree: parent map, `syntax`, `part`, expressions and
declarations** (M; needs nothing; **cut now**)
- Does: §3.1 for expressions, declarations and references;
  `syntax_of`, `operator_of`, `parent_node_of`, `part_of`, `child_of`,
  `children_of`, `nodes_of`, `enclosing_declaration_of`, `operator<=>`
  on `info`. Extends the existing walk of `kiln_subject/calls.rs` into
  the one parent map.
- Tests: `tree-identity` (rule 3 over every node of a unit),
  `tree-expression-parts`, `tree-declaration-parts`,
  `tree-reference-leaf`, `tree-implicit-absent`, `tree-template-pattern`,
  `tree-macro-null-extent`, `tree-nodes-of`, `tree-errors`,
  `tree-operator-callee` (a user's `operator&&` has a callee, the
  built-in has none), `tree-parenthesized-is-a-node`.
- Mutations: a child reported under two parts; an implicit cast
  reported as a node; `nodes_of` in walk order instead of source
  order; `part_of` of a call's object reported as `operand`.
- STOP: a written node Kiln gives no extent for and that is not a
  macro case (a Kiln defect or a KE1 gap: report).
- Cost: the map is one walk, at most 16 bytes per node, built only
  when a tree query is made (a version 0 transform pays nothing:
  counter `tree-built` is 0 for the rename suite).

**API-T2 ([WP-198](../wp/WP-198.md)). Statements as nodes** (M; needs API-T1; swaps to KR10 when it lands)
- Does: the statement sort, the statement syntaxes and parts, extents
  by the interim rule of §7.5 (exact or null).
- Tests: `statement-parts-if`, `statement-parts-loops`,
  `statement-parts-switch-try`, `statement-extent-semicolon`,
  `statement-extent-macro-null`, `statement-declaration`,
  `statement-in-lambda`, `statement-template`.
- Mutations: an extent that stops before the `;`; an `if` with an
  init-statement reporting it as `condition`; a statement from a macro
  body given a file extent.
- STOP: the interim cannot tell where a statement ends without
  guessing (it must be null there; list the shapes for KR10).
- Cost: no per-statement allocation beyond the map entry.

**API-T3 ([WP-199](../wp/WP-199.md)). Clauses as nodes** (S; needs API-T1; swaps to KR11)
- Does: the clause sort; mem-initialisers (interim extents: to the
  matching closing bracket, §7.5), base-specifiers, captures, template
  arguments and attributes as nodes with null extents until KR11,
  init-captures with extents.
- Tests: `clause-member-initializer`, `clause-target-reference`,
  `clause-base`, `clause-capture`, `clause-template-argument`,
  `clause-null-extent-is-not-editable`,
  `clause-member-initializer-extent-closing-bracket`,
  `clause-member-initializer-braced-nested`.
- Mutations: a mem-initialiser's extent taken from the constructor's
  declaration order instead of the written order; a delegating
  constructor's clause reported with a member target; the extent
  stopping at the initialiser's last token, before `)`.
- STOP: none beyond the common ones.
- Cost: negligible.

**API-Q1 ([WP-200](../wp/WP-200.md)). Constructions as calls; entity queries** (M; **TB** for
`is_dependency`, which is the trusted base's function; needs API-T1)
- Does: §3.2 and §3.3: `calls_to` over constructions, `is_class`,
  `is_constructor`, `is_data_member`, `members_of`, `template_of`,
  `type_entity_of`, `variables_of`, `references_into`,
  `references_within`, `how_found`, `is_dependency`, `is_operator`.
- Tests: `construction-variable`, `construction-member-initializer`,
  `construction-temporary-and-cast`, `construction-new`,
  `construction-braced`, `construction-not-aggregate`,
  `calls-to-grows-feature-macro`, `variables-of-equals-filter`,
  `references-into-equals-filter`, `references-within-equals-filter`,
  `how-found-each`, `is-dependency-matches-verify`,
  `is-dependency-specialisation-of-dependency-template`,
  `is-dependency-one-units-view`.
- Mutations: an aggregate initialisation reported as a construction;
  `variables_of` missing a reference-typed variable; `is_dependency`
  judged by spelling location where verify judges by expansion.
- STOP: `is_dependency` cannot be made the same function the trusted
  base calls (it must be one function, not two that agree).
- Cost: each index one pass over the reference table, built on first
  use; `how_found` O(1).

**API-V1 ([WP-184](../wp/WP-184.md)). Values and `constant_value_of`** (M; needs nothing; **cut when
KS5 has been sent**)
- Does: §7.1 and §7.2 rules 1 and 7: run-time semantics; the subject's
  semantic state retained for evaluation; the snapshot, so that no
  query's answer depends on what was evaluated before it.
- Tests: `value-bool-int-string`, `value-enum`, `value-not-constant`,
  `value-wide-integer`, `value-equality`, `value-of-template-dependent`,
  `value-memoised` (a counter), `value-errors`,
  `value-is-constant-evaluated-is-false`, `value-if-consteval-takes-else`,
  `value-constexpr-variable-initialiser-own-mode`,
  `value-query-order-independent` (every listing query, before and
  after a fold that instantiates a template: equal),
  `value-interim-null-where-mode-matters`.
- Mutations: a non-constant reported as zero; an unsigned value read
  as signed; a string value that stops at an embedded NUL;
  `is_constant_evaluated()` folded to `true`; an instantiation made by
  a fold appearing in `references_to`.
- STOP: the snapshot cannot be kept exact at the pin for some table
  (name the table; that is KS5's third point, and the package returns
  rather than ship an order-dependent query). **STOP: the non-manifest
  mode.** The pin's fold is manifestly constant-evaluated. Until KS5
  is answered the package ships the interim of §7.5 (a value only
  where the mode provably makes no difference, null elsewhere); if
  that cannot be decided exactly for some expression it is null, and
  if the interim would have to *guess* what a callee's body does, the
  package stops and returns the shape. It never returns a value
  computed in the wrong mode.
- Cost: retained state must not raise the peak resident size of a
  subject unit by more than a few percent (counter in the harness);
  if it does, stop and report the number.

**API-V2 ([WP-201](../wp/WP-201.md)). Assumptions, the fold under them, side effects** (M; needs API-V1,
API-T1; swaps the fold to KS6; **TB review** of the side-effect rule,
which API-D4a implements a second time)
- Does: §7.2 rules 2 to 6 with the interim fold and the side-effect
  walk of rule 4 over Kiln's full tree. The host's implementation
  only: the trusted base has its own (API-D4a), and no crate is shared.
- Tests: `assume-site`, `assume-fold-logical`, `assume-fold-conditional`,
  `assume-fold-comparison`, `assume-beyond-interim-is-null`,
  `assume-type-mismatch`, `side-effects-call`, `side-effects-assumed-node`,
  `side-effects-unevaluated-operand`, `side-effects-conservative`,
  `side-effects-constexpr-call-is-an-effect`,
  `side-effects-implicit-conversion-function`,
  `side-effects-temporary-destructor`, `side-effects-overloaded-operator`,
  `assume-user-defined-logical-and-not-short-circuit`,
  `assume-absorbs-subtree`.
- Mutations: the right of `false && x` treated as evaluated; an
  assumed call still counted as a side effect; an arithmetic fold the
  interim does not prove returning a value; a `constexpr` callee
  treated as effect-free; the walk made over written nodes only; a
  user's `operator&&` folded as the built-in.
- STOP: a shape where the interim would have to guess.
- Cost: linear in the expression; memoised per (node, assumptions).

**API-V3 ([WP-202](../wp/WP-202.md)). `access_of`** (S; needs API-T1)
- Tests: `access-read-write`, `access-compound`, `access-address`,
  `access-bind-argument`, `access-bind-return`, `access-member-call`,
  `access-capture`, `access-discarded-unevaluated`,
  `access-template-dependent-is-other`, `access-unknown-is-other`.
- Mutations: a `const T &` binding reported as `read`; a by-default
  reference capture reported as `none`; array decay reported as `read`.
- STOP: a context that is none of the listed and looks common: add it
  to the open enumeration through the coordinator, do not map it to a
  neighbour.
- Cost: O(1) per call.

**API-C1 ([WP-203](../wp/WP-203.md)). Code categories, `literal`, list copies, the raw counter** (M;
needs API-T1, API-V1)
- Does: §5.1; `category_of`; `copy(owner, part)`; `counter raw-code`
  in the run output and report; the test that Slip's own examples and
  L2 count zero.
- Tests: `category-of-each`, `literal-bool-int-string`,
  `literal-subject-type-suffix`, `copy-list-statements`,
  `copy-list-arguments`, `raw-counted`, `raw-zero-in-examples`.
- Mutations: `cat` of two expressions keeping category `expression`;
  a literal printed with the transform's integer width.
- STOP: none beyond the common ones.
- Cost: one byte per piece.

**API-C2 ([WP-182](../wp/WP-182.md)). Fragments: the header's compile-time checks** (S; needs nothing;
**cut now**)
- Does: `fixed_text`, the seven templates, the `consteval` lexer of
  §5.2 rule 4's table, as header code with tests that are *expected
  compile errors* of the transform. It is the conservative checker;
  API-C3 is the authority.
- Tests: `fragment-compile-hole-count`, `fragment-compile-unbalanced`,
  `fragment-compile-free-identifier`, `fragment-compile-bad-kind`,
  `fragment-compile-list-fill`, `fragment-compile-ok`,
  `fragment-compile-attribute-name-ok`, `fragment-compile-contextual-keyword-ok`,
  `fragment-compile-udl-suffix-rejected`, `fragment-compile-member-after-dot-rejected`,
  `fragment-compile-designator-rejected`, `fragment-compile-destructor-hole`.
- Mutations: a keyword list missing a C++26 keyword (a free
  identifier slips through as a keyword, or the reverse); a string
  literal's contents lexed as identifiers; an identifier after `.`
  accepted; `1_km` accepted.
- STOP: Kiln cannot evaluate the lexer at compile time within the
  transform budgets (report the fragment and the step count).
- Cost: compile-time steps linear in the text.

**API-C3. Fragments: the host** (M; needs API-C1, API-C2)
- Does: the pattern parse at load in the hosts of §5.4 for
  `expression`, `statement`, `declaration` and `type` with the hole
  kinds of revision 1; the "looked up no name" test; the recorded
  shape; fills and their category checks; hole precedence with
  associativity and the template `>` rule; parentheses.
- Tests: `fragment-expression`, `fragment-statement`,
  `fragment-declaration`, `fragment-type`, `fragment-fill-category`,
  `fragment-repeated-hole`, `fragment-name-hole-declares`,
  `fragment-load-grammar-error`, `fragment-in-template-late-error`,
  `fragment-parentheses-needed`, `fragment-parentheses-not-added`,
  `fragment-parentheses-same-precedence-right-operand`,
  `fragment-parentheses-greater-in-template-argument`,
  `fragment-raw-fill-counted`, `fragment-load-name-looked-up-rejected`,
  `fragment-load-macro-name-rejected`, `fragment-namespace-scope-host`,
  `fragment-member-host`, `fragment-shape-recorded`.
- Mutations: parentheses added round a primary expression; a
  grammar error reported at the first use instead of at load; a
  `spell` fill accepted in a `name` hole; `a - (b - c)` printed
  without its parentheses; a fragment accepted although its parse
  looked a name up.
- STOP: a fragment kind none of the hosts can parse without a
  crate-private parser entry (name it; the request to Kiln is then a
  public entry, and the kind stays unsupported until it lands).
- Cost: one parse per distinct text per job.

**API-E1. `replace` on a node; `refused`** (M; needs API-T1, API-C1)
- Does: §4.2, §4.3: the error model, the tier and directive checks,
  category, type, precedence; lowering to version 0's `replace`.
- Also: the token-merge rule at apply (§4.3).
- Tests: `apply-no-merge-ampersand`, `apply-no-merge-minus`,
  `apply-no-merge-identifier`, `apply-no-merge-greater`,
  `replace-node-value-category`, `replace-node-literal-by-constant-name-ok`,
  `replace-node-lvalue-place-prvalue-refused`,
  `replace-node-template-pattern-dependent-refused`,
  `replace-node-template-pattern-non-dependent-ok`,
  `replace-node-stringised-argument-refused` (`assert`),
  `uncovered-argument-old-root-token-reported` (`NDEBUG`),
  `replace-node-expression`, `replace-node-statement`,
  `replace-node-tier1`, `replace-node-macro-body-refused`,
  `replace-node-crossing-refused`, `replace-node-directive-refused`,
  `replace-node-not-owned-refused`, `replace-node-category`,
  `replace-node-type`, `replace-node-parentheses`,
  `refused-has-no-effect`, `refused-caught-continues`.
- Mutations: a refused verb leaving an edit behind; the type check
  comparing before the lvalue-to-rvalue conversion; an lvalue replaced
  by a prvalue of its type accepted; a directive inside a *copied*
  node treated as inside deleted bytes; `&` and `&c` written adjacent.
- STOP: a case where the type of a copy at its landing cannot be
  known in map.
- Cost: O(1) plus tokens of the node's boundary.

**API-E2a. Lists: views, claims, `remove`, the lowering** (L; needs API-E1,
API-T2, API-T3, API-F2)
- Does: §4.5 to rule 2, rules 6 and 8, §4.5.1: list claims and views
  in the shard (their own section), the comparison of views
  (`list_differs`), the lowering of removals.
- Tests: `list-remove-first-middle-last` for each list kind (one
  directory per kind), `list-remove-all-introducer`,
  `list-remove-two-neighbours-two-observers`,
  `list-remove-under-two-guards`, `list-remove-statement-lines`,
  `list-remove-comment-policy`, `list-remove-sole-body-refused`,
  `list-remove-declarator`, `list-separator-from-macro-refused`,
  `list-directive-refused`, `list-view-differs-two-configurations`,
  `list-view-equal-no-directive`, `list-observer-without-claim-no-vote`;
  pipeline: `tests/transform/lists/shared-header-forty-observers`,
  `…/argument-under-ifdef`.
- Mutations: a trailing comma left when the last element goes; the
  `:` kept when every mem-initialiser goes; two removals in one list
  lowered to overlapping edits; two different views lowered by the
  first one's separators.
- STOP: a list kind whose separators cannot be located exactly at the
  pin (it stays refused until KR11; say which).
- Cost: lowering O(m log m) per touched list; reduce's memory per
  list, not per run. Test with a 10 000-element enumerator list.

**API-E2b. Lists: `insert`, positions, `reorder`** (M; needs API-E2a, M4-F1:
it lowers to 09's insertion format)
- Does: §4.5 rules 3 to 5.
- Tests: `list-insert-front-back-empty`, `list-insert-order-two-transforms`,
  `list-insert-order-explicit-key`, `list-insert-order-by-content-key`,
  `list-insert-order-same-in-observers-seeing-different-headers`
  (review 2, MF3), `list-insert-equal-collapses`,
  `list-insert-two-equal-elements-need-two-order-keys`, `list-reorder`, `list-reorder-and-remove`,
  `list-reorder-divergent`, `list-carried-edit-in-moved-element`.
- Mutations: inserts at one position in arrival order, or by the
  call's sequence number in an evaluation; a permutation applied
  before a removal's indices are fixed.
- STOP: none beyond the common ones.

**API-E2c. Lists: optional parts, packs, variadics, template parameters**
(S; needs API-E2a)
- Does: §4.5 rule 7 and §4.5.2.
- Tests: `list-optional-else`, `list-optional-else-token-found`,
  `list-optional-initializer`, `list-optional-default-argument`,
  `list-pack-is-one-element`, `list-variadic-tail-kept`,
  `list-variadic-tail-last-parameter-removed`,
  `list-template-parameters-not-emptied`, `list-template-arguments-emptied`,
  `list-trailing-comma-kept`.
- Mutations: `template <>` produced; the `, ...` removed with the
  last named parameter; `else` taken from a recorded location that is
  the `if`'s.
- STOP: an introducer that is not the token expected (it must be
  `rebuilt`; list the shapes).

**API-E3. Declarations landing in a scope: the landing checks** (M;
needs API-E2b, API-C3)
- Does: §4.4, for copies, `declare` fills and `identifier` fills, in
  sequences, classes and namespaces.
- Tests: `hoist-ok-last-statement`, `hoist-shadowing-later-use`,
  `hoist-shadowing-parameter`, `hoist-shadowing-macro-token`,
  `hoist-shadowing-dependent-name`, `hoist-lifetime-destructor`,
  `hoist-lifetime-extended-temporary`, `hoist-lifetime-trivial-ok`,
  `hoist-jump-switch`, `hoist-jump-label`, `hoist-using-directive`,
  `hoist-on-insert`, `hoist-in-fragment`, `hoist-single-statement-place`,
  `landing-new-local-name-occurs-refused`, `landing-new-member-declared-refused`,
  `landing-directive-fragment-refused`.
- Mutations: H1 looking only *after* the block; H2 ignoring a
  reference bound to a temporary; the checks run for `replace` and
  not for `insert`; a `name` fill not counted in `N`.
- STOP: destructor triviality is not available for some type at the
  pin (refuse there and report the type).
- Cost: one token index per compound, on first landing.

**API-E4. Wrap** (S; needs API-E1)
- Tests: `wrap-alone`, `wrap-with-inner-edit`,
  `wrap-with-replacement-divergent`, `wrap-with-copy-elsewhere`,
  `wrap-two-divergent`, `wrap-two-copies-is-not-a-wrap`.
- Mutations: the wrap carried along with a copy of the node; two
  wraps applied in arrival order; a wrap composed with a replacement
  of the same node.
- STOP: any existing rejection test of `spec/edits.md` §5 must
  change: stop (after review 1 a wrap accepts nothing version 0
  rejected except a wrap beside a copy of the node elsewhere).
- Cost: none.

**API-E5 ([WP-183](../wp/WP-183.md)). Stances: `keep` and `refuse`** (S; needs nothing; **cut now**)
- Does: the two verbs with `stance_options` in their signatures. Only
  the default guard is accepted: any other throws `unsupported` until
  API-F2, which implements guarded stances and removes the throw.
- Tests: `stance-keep-objects`, `stance-keep-and-same-edit`,
  `stance-refuse-is-a-finding`, `stance-refuse-fails-group`,
  `stance-guard-unsupported-before-guards`.
- Mutations: `keep` from one observer overridden by a `replace` from
  another; `refuse` reported and the group applied anyway.
- STOP: `spec/edits.md`'s stances mean something the two verbs cannot
  be mapped to exactly.
- Cost: none.

**API-E6. Re-indentation at apply** (M; needs API-E2a)
- Tests: `indent-unwrap`, `indent-raw-string-untouched`,
  `indent-block-comment-untouched`, `indent-tabs-and-spaces`,
  `indent-macro-continuation`.
- Mutations: a shift applied inside a raw string literal.
- STOP: any case where the shift could change a token.
- Cost: linear in the moved bytes.

**API-E7. Specifier, qualifier, attribute and declarator lists** (M;
needs API-E2b, API-C5, API-T4; attribute extents swap to KR11)
- Does: the four lists as editable lists with the lowering of §4.5
  (the `[[ ]]` introducer, where a first attribute goes).
- Tests: `specifier-insert-noexcept`, `specifier-remove-virtual`,
  `specifier-insert-override-order`, `qualifier-insert-const`,
  `specifier-from-macro-refused`, `attribute-insert-first`,
  `attribute-insert-joins-existing`, `attribute-remove-last-removes-brackets`,
  `declarator-insert-second`, `declarator-remove-last-removes-declaration`;
  pipeline: `tests/transform/generality/nodiscard`, `…/hoist-bound`.
- Mutations: `noexcept` put after a trailing return type; a second
  `[[ ]]` written where one exists; an attribute placed after the
  declarator.
- STOP: the declarator's parts are not locatable at the pin.

**API-F1 ([WP-204](../wp/WP-204.md)). Facts: declaration, boolean and set contributions, the fold**
(M; needs nothing; **cut now**)
- Does: §8.1 less guard-valued contributions and `sum`; a facts
  section in the shard; the streaming fold in reduce.
- Tests: `fact-all-of`, `fact-any-of`, `fact-key-set`,
  `fact-keyed-by-entity-across-units`, `fact-whole-run`,
  `fact-same-name-different-fold`, `fact-duplicate-contributions`,
  `fact-same-name-two-transforms-are-two-facts`,
  `fact-order-independent` (two shard orders, equal output).
- Mutations: a fold that counts a header's contribution once per
  includer where it matters (`key_set` size); the fact's name not in
  the key; the transform not in the key.
- STOP: none beyond the common ones.
- Cost: streaming; memory bounded by one key.

**API-F2. Guards** (M; needs API-F1)
- Does: §8.2, §8.4, §8.7's options: `guard` in canonical form,
  `holds`, `contributed`, `examined`, `examined_everywhere`, `.when`
  on edits, **stances** and declarations, the OR rule with its three
  conditions.
- Tests: `guard-holds-needs-contribution`, `guard-not-holds-empty`,
  `guard-contributed`, `guard-false-is-absent`,
  `guard-same-edit-same-guard-collapses`, `guard-same-edit-or`,
  `guard-different-edits-divergent`, `guard-examined-everywhere-failed-unit`,
  `guard-on-declaration`, `guard-is-opaque` (a compile error),
  `guard-canonical-commuted-collapses`, `guard-canonical-nested-flattened`,
  `guard-examined-scoped-to-includers`, `guard-examined-unknown-includes`,
  `guard-examined-preprocessing-failed-includes-everything`,
  `guard-false-leaves-no-stance`, `guard-on-keep`, `guard-on-refuse`,
  `guard-or-other-observer-still-verifies`;
  pipeline: `tests/transform/guards/member-across-units`.
- Mutations: `all_of` over nothing true; a false-guarded edit
  recorded as a `keep`; a failed observer not making
  `examined_everywhere` false; `a && b` and `b && a` as two guards; a
  failed unit that does not include the entity's file making
  `examined(e)` false; a `refuse` under a false guard reported.
- STOP: none beyond the common ones.
- Cost: one evaluation per distinct guard.

**API-F3. Guard-valued contributions: the solver** (M; needs API-F2)
- Does: §8.3.
- Tests: `solve-chain`, `solve-all-of-cycle-greatest`,
  `solve-any-of-cycle-least`, `solve-negative-cycle-error`,
  `solve-mixed-component-error`, `solve-stratified-negation`,
  `solve-order-independent`, `solve-budget`.
- Mutations: least solution taken for an `all_of` cycle; a negative
  cycle resolved to false instead of an error.
- STOP: the graph does not fit the budget on the test of 10 million
  contributions (report the shape; do not spill silently).
- Cost: linear; peak memory counted and budgeted.

**API-F4. Named groups** (M; needs API-F2)
- Does: §8.5; a named-groups section; union across shards.
- Tests: `group-of-across-units`, `group-of-tag`,
  `group-of-fails-whole`, `group-require`,
  `group-false-guard-member-absent`.
- Mutations: the group's name including the observer; a rejected
  member in one shard not failing members in another.
- STOP: `spec/edits.md` §4.7's transitivity cannot be kept streaming.
- Cost: union-find over group names, external if large.

**API-F5. The `reduce` entry and rounds** (L; needs API-F2, M4-C1: on 09's rounds and store)
- Does: §8.6.
- Tests: `round-zero-prior-empty`, `round-request-from-map`,
  `round-request-from-reduce`, `round-only-last-effects`,
  `round-limit-not-converged`, `round-prior-key-set-this-units-entities`,
  `round-prior-key-set-large` (10⁵ members, a unit that sees three),
  `round-prior-key-set-order-by-key`,
  `reduce-entry-reads-folded`, `reduce-entry-no-edits`,
  `round-deterministic-two-schedules`.
- Mutations: edits of round 0 surviving into the result; `prior`
  reading the current round; the limit applying the last round's
  edits.
- STOP: an entry named `reduce` conflicts with anything version 0's
  suite relies on beyond `entry-reserved`.
- Cost: a round is one map; the harness reports rounds and their
  wall time separately; `prior(key_set)` is a probe per member the
  unit's key filter passes, never a scan per unit.

**API-Q5 ([WP-205](../wp/WP-205.md)). Function properties, overrides, callees as resolved** (M;
needs API-T1)
- Does: `is_noexcept`, `is_virtual`, `is_const_member`,
  `overrides_of`, `callees_of(function)` including implicit calls.
- Tests: `function-properties`, `overrides-direct-and-transitive`,
  `callees-implicit-destructor`, `callees-implicit-conversion`,
  `callees-template-dependent`.
- Mutations: `callees_of` equal to written calls.
- STOP: implicit calls are not all recorded at the pin (list which;
  a request to Kiln is then drafted by the coordinator).

**API-R1a. Declared relocations and decision lists** (M; **TB** review of
what feeds `Declared`; needs API-F2, API-Q1, API-E1)
- Does: §6.1, §6.2 to the rules: `expect_relocated`, `expect_kept`,
  `namespace_in`, post-image names, decision lists in the shard (a
  section) and their resolution in reduce; the no-hole rule for
  `spell` and `identifier` edits.
- Tests: `relocated-declared`, `kept-under-guard`,
  `namespace-in-not-declared-here`, `decision-list-resolved-in-reduce`,
  `decision-list-four-variants`, `spell-edit-is-not-a-site`,
  `existing-beside-moved` (WP-144's `untouched-beside-moved`, through
  `expect_existing`), `existing-local-by-file`, `existing-whole-namespace`,
  `existing-not-mapped-in-spelling`, `existing-in-one-observer-moved-in-another-not-verified`.
- Mutations: a variant chosen in map; a `kept` entry written although
  its guard was false.
- STOP: any disagreement between `expect_relocated` and the namespace
  rule of `spec/verify.md` §2.1. (Revision 2's STOP for owned code
  already in the destination is **resolved**: WP-144 landed, §6.2
  takes it, `expect_existing` feeds its lists.)

**API-R1b. The rules for written names** (L; needs API-R1a, M4-R1a, M4-R1b: binds 09's rule engine)
- Does: R1 to R5 and R7 to R9; the destination set (inline
  namespaces, directives, every observer).
- Tests: `requalify-r2-kept-no-edit`, `requalify-r2-through-directive-target-stays`,
  `requalify-r2-through-directive-target-moves`, `requalify-r3-qualifier-mapped`,
  `requalify-r3-leading-colons`, `requalify-r3-split-namespace`,
  `requalify-r3-alias-kept`, `requalify-r3-alias-replaced`,
  `requalify-r4-target-stays`, `requalify-r4-context-stays`,
  `requalify-r5-destination-declares`, `requalify-r5-declared-in-other-observer`,
  `requalify-r5-inline-namespace`, `requalify-r5-directive-in-destination`,
  `requalify-r7-member`, `requalify-r8-tier1`, `requalify-r8-body-refused`,
  `requalify-r9-dependent-refused`, `requalify-dependency-file-skipped`;
  pipeline: `tests/transform/relocate/two-view`, `…/dependency-keeps-old-root`,
  `…/new-root-already-used`, each ending in `slip verify` with every
  entity digest-equal.
- Mutations: R5 consulting this unit only; R5 ignoring an inline
  namespace of the destination; a leading `::` added; a reference in
  a dependency file edited; a name found through a directive kept
  when its target moved.
- STOP: any case where a rule would have to guess what lookup does
  (qualify or refuse instead, and list it).
- Cost: the destination-names record under 1 MB per shard.

**API-R1c. ADL, operators, the bulk form** (M; needs API-R1b, M4-R2, M4-R6; R6b swaps to
KR12)
- Does: R6a, R6b's interim, `requalify(span)` as one host call with
  its `refuse` stances and reports.
- Tests: `requalify-r6-adl-together`, `requalify-r6-adl-split-function`,
  `requalify-r6b-operator-together-kept`, `requalify-r6b-operator-split-refused`,
  `requalify-r6b-member-operator-kept`, `requalify-r6b-range-for-begin-end`,
  `requalify-r6b-structured-binding-get`, `requalify-r6b-rewritten-comparison`,
  `requalify-bulk-equals-loop`, `requalify-guarded-variants`,
  `requalify-bulk-refuse-stance-guarded`.
- Mutations: an ADL call left unqualified when its associated
  namespace stays; an operator use not examined because it has no
  reference row; a range-`for` whose `begin` is found by ADL across
  the split kept.
- STOP: an implicit lookup the tree does not show at the pin (list
  it for KR12; it must be refused by construct, not skipped).
- Cost: one host call for the bulk form; under a second per unit for
  300 000 references (counter `requalify-ns`).

**API-R2. `insert_using_directive`** (M; needs API-R1b, M4-R4)
- Does: §6.4: the directive claim, the identifier set per position,
  the reduce-time proof, the guard atom in decision lists.
- Tests: `directive-proved-inserted`, `directive-captures-not-inserted`,
  `directive-captures-in-other-observer`, `directive-false-uses-qualified`,
  `directive-true-uses-kept`, `directive-inline-namespace-of-nominated`,
  `directive-dependent-name-counts`, `directive-fragment-refused`.
- Mutations: the proof made from this observer's tokens only; a
  directive inserted with its guard false; uses left unqualified
  under a false guard.
- STOP: the proof would need lookup (it must stay a token test, or
  the guard is false).
- Cost: one identifier set per (observer, position).

**API-E8. `reopen`** (M; needs API-E2a, API-R1a, M4-F1, M4-M1b)
- Does: §4.9.
- Tests: `reopen-middle`, `reopen-first-no-empty-block`,
  `reopen-last-no-empty-block`, `reopen-neighbours-one-run`,
  `reopen-nested-chain`, `reopen-with-rename-composed`,
  `reopen-member-holding-directive-ok`, `reopen-run-stops-at-directive`,
  `reopen-braces-from-macro-refused`, `reopen-inline-namespace-repeated`,
  `reopen-under-false-guard-absent`, `reopen-order-preserved`.
- Mutations: the member's bytes moved; an empty `namespace acme { }`
  left at the start; a run spanning an `#else`; the reopened block
  given the pre-rename name.
- STOP: a shape where the braces written depend on a configuration
  (it must be refused).

**API-D1a ([WP-185](../wp/WP-185.md)). The tree digest and the spine** (M; **TB**; needs nothing;
**released**)
- Does: the tree digest (balanced Merkle over children) of an entity
  and of a subtree at a place, computed in the walk that computes the
  entity digest; the holed digest given a set of places; the spine as
  a function from an entity and a set of places to the stored,
  content-addressed form; the holed digest recomputed from a spine for
  any subset; the spine's cross-check against the stored tree-digest
  root; the authentication tree (extents, written or implicit) and its
  root; the walk from a byte range down to the node none of whose
  children covers it, with the three ties of §9.2; the tree fallback.
  No shard section
  yet.
- Tests (verification suite): `node-digest-shape-and-names`,
  `node-digest-local-by-place`, `holed-digest-hole-count-irrelevant`,
  `holed-digest-container-shallow-kept`, `holed-digest-expression-hole-type`,
  `spine-subset-equals-direct` (property test over random site
  subsets), `spine-size-bound`, `spine-fan-out-bounded` (a
  10 000-statement block), `spine-root-equals-stored-tree-digest`,
  `spine-of-another-entity-rejected`, `spine-altered-rejected`,
  `spine-content-addressed-equal-claims-one-spine`,
  `site-smallest-covering-node`, `site-claim-names-larger-node-gets-smaller-hole`;
  review 3: `spine-extent-altered-rejected`, `spine-stops-above-the-edit-rejected`
  (`f(0)` for an edit of `0`), `site-implicit-node-is-never-a-hole`,
  `site-one-macro-extent-outermost-written-node`,
  `site-range-spelling-two-nodes-unaligned` (an argument expanded
  twice), `spine-larger-than-tree-stores-tree` (a chain of 5 000 `+`),
  `spine-per-specialisation-content-addressed`; review 4:
  `spine-reaches-copy-sources-inside-site` (`if (c) { A; B; }`),
  `spine-copy-source-altered-rejected`,
  `copy-source-outside-sites-read-from-post-image`,
  `site-equal-extent-outermost-written-node` (`Foo(x)`, no macro),
  `site-insertion-at-first-byte-is-a-gap`, `site-insertion-at-last-byte-is-a-gap`,
  `spine-hashed-by-position-shared-node`,
  `spine-roots-and-key-in-every-shard-body-in-one`, `spine-body-missing-unaligned`.
- Mutations: a container's callee left out of its shallow digest; a
  hole hashing its content's size; the spine's digest for a subset
  differing from the direct one; the cross-check skipped; the hole
  taken from the claim's node instead of the byte edit.
- STOP: any field of the existing entity digest that cannot be
  attributed to one node (then the holed digest is not defined for
  it; return the field).
- Cost: one bottom-up pass per entity; spine size as §13.1.

**API-D1b. Sites, the alignment, the verdict** (L; **TB**; needs API-D1a, API-E1; **held**)
- Does: §9.2 rules 1 to 4 and 8: sites from the edit set through the
  offset map, the spine in the shard for claims (a section), the
  alignment obligation in verify, `verified-as-declared`, `unaligned`.
- Tests (verification suite): `alignment-unrelated-call-changes-fails`
  (review 1's case: an edit in one statement, another statement's
  overload changes), `alignment-container-callee-changes-fails`,
  `alignment-implicit-conversion-at-edge-fails`,
  `alignment-name-after-unwrap-rebinds-fails`, `alignment-ok`,
  `alignment-requalify-has-no-hole`, `alignment-identifier-edit-has-no-hole`,
  `alignment-observer-without-spine-reparses`, `alignment-unaligned-is-not-a-pass`,
  `alignment-template-pattern-dependent-hole-unaligned` (review 2:
  `g(t + 1)` to `g(t)`), `alignment-template-pattern-non-dependent-ok`,
  `alignment-changed-function-callers-by-declaration-place`,
  `alignment-changed-function-caller-other-overload-fails`,
  `alignment-changed-function-merge-not-verified` (review 3's
  `s103_merge.cpp`: within one unit, and across two units),
  `alignment-changed-function-collides-with-dependency-not-verified`,
  `alignment-changed-entity-first-declaration-in-unit`,
  `alignment-specialisation-holed-at-pattern-extent`,
  `alignment-specialisation-outside-hole-differs-fails`,
  `alignment-templated-generic-lambda-dependent-unaligned`,
  `alignment-templated-local-class-dependent-unaligned`,
  `alignment-landed-fragment-dependent-unaligned`,
  `alignment-landed-spell-dependent-unaligned`,
  `alignment-edge-lvalue-to-rvalue-absorbed` (`42` to `kAnswer`),
  `alignment-reparse-budget-exceeded-unaligned`,
  `alignment-dependent-place-unaligned` (review 4's
  `r4_dependent_place.cpp`), `alignment-dependent-place-full-expression-boundary`,
  `alignment-templated-unwrap-before-dependent-call-unaligned`,
  `alignment-specialisation-shared-node-hashed-by-position`,
  `alignment-specialisation-pack-expansion-unaligned`,
  `alignment-specialisation-budget-exceeded-unaligned`,
  `alignment-specialisation-on-one-side-only-not-verified`,
  `alignment-created-entity-key-collides-not-verified`,
  `alignment-wrap-insertion-is-not-a-site`, `alignment-paired-directive-is-not-a-site`,
  `verdict-as-declared-not-verified`, `outside-sites-still-compared`.
- Mutations: the whole entity exempted; a `requalify` edit given a
  hole; the obligation checked in one observer only; the verdict
  reported as `verified`.
- STOP: any way for a transform's own output to decide what the
  verifier accepts beyond the edit set; any need to weaken an existing
  finding; the rule of §10.3 for a `changed` entity in its users'
  digests cannot be added to `spec/verify.md` §2.2 without changing an
  existing verdict: return the case. **STOP: KS9.** A case at the
  pin where an instantiated node's extent is not its pattern node's:
  return it (it is a Kiln defect against KS9, and the trusted base's
  fallback of §9.2 is `unaligned`, never a guess).
- Cost: verify's time on an unedited unit unchanged (counter).

**API-D1c. Obligations inside a hole** (L; **TB**; needs API-D1b, API-C3; **held**)
- Does: §9.2 rules 5 to 7 and 9: carried code, **the copy ledger and
  the classification of every site** (justified claim shape, declared
  shape, or `unaligned`), literal, shape, hole type, the structured
  waiver only, the trusted base's own H2 and H3 (a structured
  binding's hidden object included), the dropped, new, moved and
  duplicated lists in the report.
- Tests (verification suite): `carried-copy-same`,
  `carried-copy-name-rebinds-fails`, `carried-copy-local-outside`,
  `carried-copy-type-changes-fails`, `carried-with-inner-edit`,
  `hole-type-changes-fails`, `hole-type-waived-by-expect-changed`,
  `hole-type-note-does-not-waive`, `literal-wrong-value-fails`,
  `shape-destination-parses-differently-fails`,
  `scope-change-destructor-listed`, `scope-change-trivial-not-listed`,
  `dropped-code-listed`, `new-code-listed`; and review 2's four:
  `ledger-duplicate-statement-listed` (`insert(after(s), copy(s))`
  with `free(p)`: listed with multiplicity 2, never under-assumption),
  `ledger-swap-equal-typed-holes-listed` (`f(x); g(y)` to `f(y);
  g(x)`), `ledger-reorder-listed` (statements, and arguments),
  `ledger-remove-and-insert-copy-listed`; with
  `ledger-in-place-copy-not-listed`, `ledger-unaccounted-bytes-unaligned`,
  `ledger-any-moved-copy-blocks-under-assumption`; review 3:
  `ledger-rebuilt-file-differs-from-overlay-unaligned`,
  `ledger-carried-site-materialisation-checked` (`use(fast_ && ok())`
  landing as `use(ok() || launch())`: `unaligned`),
  `ledger-carried-site-checked-at-every-landing`,
  `ledger-contained-node-duplicated-not-moved` (`if (c) { A; B; }`
  decided plus `insert(copy(B))`),
  `ledger-merged-list-site-exchange-listed` (`free(p); p = nullptr;`),
  `listed-every-landed-piece` (`kTimeoutA` to `0` shows the literal),
  `listed-raw-piece`, `listed-spell-and-declare`; review 4:
  `ledger-glue-piece-is-only-parenthesis-or-space`,
  `ledger-pre-image-content-hash-checked`,
  `ledger-carried-site-checked-in-each-specialisation`,
  `scope-change-structured-binding-hidden-object`,
  `default-argument-site-reports-readers`.
- Mutations: a name inside a carried node compared by spelling; a
  dropped extent missing from the report; a duplicated copy counted
  once; two copies in one site compared as a set instead of in order;
  a note accepted as a waiver; the shape taken from the pattern parse without looking at
  the destination.
- STOP: as API-D1b.

**API-D2. Removed and created entities** (M; **TB**; needs API-D1c, API-F2, API-E2a,
API-C4)
- Does: §9.4's first paragraph; `expect_removed`, `expect_created`
  and `Declared.created`; reduce writes only declarations whose guards
  held.
- Tests: `removed-entity-gone`, `removed-entity-still-referenced-fails`,
  `removed-reference-outside-dropped-extent-fails`,
  `removed-under-false-guard-not-declared`, `created-entity-spelled`,
  `created-not-created-fails`, `created-two-of-one-key-fails`.
- Mutations: a removed entity's surviving reference accepted; a
  reference to it accepted because its entity "had an exemption".
- STOP: as D1.

**API-D3. Layout** (M; **TB**; needs API-D2)
- Does: §9.4: `expect_layout_changed`, `Declared.layout`, the masked
  comparison of the listed classes' layout fields, the report block.
- Tests: `layout-listed-class-masked`, `layout-and-other-difference-fails`,
  `layout-containing-class-must-be-listed`, `layout-not-declared-fails`,
  `layout-listed-but-unchanged-fails`, `layout-sizeof-constant-is-a-finding`,
  `layout-report-states-limit`.
- Mutations: a constant computed from the layout masked; a class
  that merely contains a listed class masked without being listed.
- STOP: KQ1's field list does not separate a class's layout fields
  (then this needs Kiln; stop).

**API-D4a ([WP-186](../wp/WP-186.md)). Typed claims, root assumptions, the trusted base's checker**
(L; **TB**; needs nothing; **released**; the evaluator swaps to KS6.
What needs the site classes of API-D1c and the justifications of API-V4,
rule 8's verdict and the `verdict-*` and `ledger-*`-dependent tests,
is done in API-D4b)
- Does: §9.3 rules 1 to 4, 7 and 8: claims in the plan,
  `Declared.assumptions`, the trusted base's **own** fold and
  side-effect check (no crate shared with the host),
  `verified-under-assumption`, the differential test against API-V2.
- Tests (verification suite): `root-site-listed`, `root-site-absent-fails`,
  `root-lists-calls-inside`, `claim-neutral-holds`, `claim-neutral-user-operator-fails`,
  `claim-decided-holds`, `claim-decided-init-statement-not-justified`,
  `claim-decided-label-in-untaken-branch-not-justified`,
  `claim-decided-while-true-not-justified` (review 2, blocker 2),
  `claim-decided-while-false-holds`, `claim-decided-for-with-init-not-justified`,
  `claim-decided-co-await-in-dropped-part-not-justified`,
  `claim-same-value-holds`, `claim-same-value-other-type-fails`,
  `claim-same-value-negative-zero-fails` (`0.0` and a `-0.0`
  constant), `claim-same-value-array-fails` (`"abc"` and `kName`),
  `claim-same-value-dynamic-initialisation-fails` (`const int kAnswer
  = compute();`), `claim-same-value-pointer-fails`,
  `claim-same-value-const-integral-constant-initialiser-holds`,
  `claim-same-value-long-double-padding-ignored`, `claim-same-value-nullptr-holds`,
  `claim-decided-do-while-false-holds`, `claim-decided-do-while-true-not-justified`,
  `claim-decided-do-while-break-in-body-not-justified`,
  `claim-configuration-dependent-listed`,
  `verdict-under-assumption-needs-every-site-a-claim`,
  `claim-constant-holds`, `claim-other-value-is-a-finding`,
  `claim-is-constant-evaluated-not-folded` (review 1's B2 case),
  `claim-if-consteval-not-folded`, `claim-side-effect-not-justified`,
  `claim-undeclared-assumption-fails`, `claim-drop-holds-macro-not-justified`,
  `drop-without-claim-stays-listed`, `verdict-under-assumption`;
  `tests/verify/fold-differential` on the corpus.
- Mutations: the claim's operator kind taken from the plan instead of
  the tree; a claim evaluated as a manifestly constant expression; a
  side effect in a dropped operand accepted; an assumed site that is
  no root accepted.
- STOP: the two evaluators differ on a corpus expression and it is
  not a defect of one of them (then the semantics of §7.2 rule 1 are
  not what Kiln does; return it).

**API-D4b. Derived assumptions** (L; **TB**; needs API-D4a, API-D1c, API-V4, API-Q1;
**held**)
- Does: §9.3 rules 5 and 6: `expect_constant`, `Declared.constants`,
  the per-observer records and their fold, proved or unproved.
- Tests (verification suite): `constant-proved`,
  `constant-other-unit-constructor-disagrees-unproved` (review 1's B3
  case), `constant-constructor-defined-nowhere-unproved`,
  `constant-written-unproved`, `constant-address-taken-unproved`,
  `constant-aggregate-unproved`, `constant-default-member-initialiser`,
  `constant-delegating-constructor`, `constant-unexamined-unit-unproved`,
  `constant-unproved-drops-stay-listed`, `constant-read-is-not-a-root`
  (review 1's `fast_ && other.isOn()`); and review 2's:
  `constant-memset-this-unproved` (`b3_memset.cpp`),
  `constant-member-function-defined-outside-database-unproved`,
  `constant-friend-defined-outside-database-unproved`,
  `constant-member-template-undefined-unproved`,
  `constant-pointer-to-void-unproved`, `constant-pointer-to-char-unproved`,
  `constant-reinterpret-cast-unproved`, `constant-bit-cast-unproved`,
  `constant-start-lifetime-as-unproved`, `constant-class-is-union-member-unproved`,
  `constant-containing-class-cast-unproved`,
  `constant-constructor-template-unproved`, `constant-inheriting-constructor-unproved`,
  `constant-public-member-proved-within-database`,
  `constant-namespace-variable-proved-within-database`,
  `constant-private-member-all-defined-proved`,
  `constant-preprocessing-failed-unit-unproved`; and review 3's:
  `constant-bit-cast-to-class-unproved` (`b3_bitcast_to.cpp`),
  `constant-launder-from-buffer-unproved`, `constant-static-cast-from-void-unproved`,
  `constant-placement-new-unproved` (`b3_bytes_storage.cpp`, all
  three), `constant-construct-at-instantiation-unproved`,
  `constant-containing-array-from-bytes-unproved`,
  `constant-crtp-write-in-instantiation-unproved`,
  `constant-template-memset-in-instantiation-unproved`
  (`b3_instantiation_only.cpp`), `constant-library-body-scanned`,
  `constant-static-dynamic-initialisation-unproved` (`b3_static_init.cpp`),
  `constant-static-constant-initialised-proved-within-database`,
  `constant-aggregate-in-one-observer-unproved`,
  `constant-private-member-pointer-reaches-outside-function-within-database`,
  `constant-tail-padding-noted`; and review 4's:
  `constant-extern-template-body-absent-unproved` (`r4_extern_template.cpp`),
  `constant-asm-operand-unproved`, `constant-variadic-argument-unproved`,
  `constant-dynamic-cast-to-void-of-base-unproved`,
  `constant-builtin-bit-cast-unproved`, `constant-builtin-launder-unproved`
  (`r4_asm_variadic.cpp`), `constant-union-member-in-instantiated-class-unproved`
  (`std::optional<C>`), `constant-splice-is-a-reference`,
  `constant-no-unique-address-noted`.
- Mutations: only constructors required to be defined; the implicit
  conversion of `this` to `void *` not seen; a non-private member
  reported as "proved" without "within the database"; the proof made
  from the observers that hold a claim only; an unproved constant's reads accepted as reviewed
  assumptions; a constructor in a unit with no edit not consulted.
- STOP: a class whose constructors cannot be enumerated across
  observers by key (templates of constructors: list the shapes; they
  are unproved, not guessed).

**API-G1. Files and includes** (M; needs API-C4, API-F2)
- Does: `create_file`, `require_include`; equal creations collapse.
- Tests: `create-file-once-from-many`, `create-file-divergent`,
  `create-file-guarded`, `include-added-once`, `include-already-there`,
  `include-order-policy`.
- STOP: the include's place needs a policy the operator has not
  given (ask).

**API-T4. Written types, declarators, attributes as nodes** (M; needs API-T1,
API-T3; swaps to KR13 and KR11)
- Does: §3.4: the `is_written_type` sort, the seven syntaxes, parts
  `type`, `inner`, `return_type`, `declarators`, `attributes`. At the
  pin: declarator chains for simple declarators, named type
  specifiers with their template arguments; null extents elsewhere.
- Tests: `type-specifier-named`, `type-specifier-template-arguments`,
  `declarator-chain-pointer-reference`, `declarator-name-leaf`,
  `declarator-array-function`, `type-id-in-template-argument`,
  `type-non-contiguous-is-two-nodes`, `attribute-list-of-declaration`,
  `written-type-null-extent-is-not-editable`.
- Mutations: `int (*f)(int)` reported with one contiguous type
  extent; a declarator's `inner` skipping a level.
- STOP: a written type the pin gives no location for and that looks
  common (list for KR13; it is null, not approximated).

**API-V4. Justifications** (S; needs API-V2, API-E1)
- Does: §7.3: `justification`, `because_neutral`, `because_decided`,
  `because_constant`, `edit_options::because`, the shape check, the
  host's own proof, the claim in the edit set (a section).
- Tests: `because-neutral-ok`, `because-neutral-wrong-shape`,
  `because-neutral-user-operator-unproven`, `because-decided-ok`,
  `because-decided-init-statement-unproven`, `because-decided-label-unproven`,
  `because-constant-ok`, `because-fold-disagrees-unproven`,
  `because-under-false-guard-absent`, `drop-without-because-is-made`,
  `because-decided-while-true-unproven`, `because-decided-while-false-ok`,
  `because-decided-co-return-unproven`, `because-same-value-ok`,
  `because-same-value-other-type-unproven`,
  `because-same-value-non-scalar-unproven`,
  `because-decided-do-while-false-ok`.
- Mutations: the claim attached without running the fold; a
  `decided` claim accepted on an `if` with an init-statement.

**API-C4. Prospective entities: `prospective`, `declare`, the tie** (M;
needs API-C5, API-F4, API-E2b)
- Does: §8.7's second half: namespace, class and local prospective
  entities; `declare` fills; uses tied to the declaring edit; "spelled
  and never declared".
- Tests: `prospective-member-spelled-across-units`,
  `prospective-local-declared-and-spelled`, `prospective-two-landings-divergent`,
  `prospective-spelled-never-declared`, `prospective-declaring-edit-rejected-drops-uses`,
  `prospective-guard-false-drops-uses`,
  `prospective-enumerator-of-prospective-enum`,
  `prospective-member-of-prospective-class`.
- Mutations: a use applied when its declaration was rejected; two
  observers' locals of one name given one key.

**API-C5. Fragment kinds and hole kinds added by revision 2** (M; needs
API-C3, API-T4)
- Does: `declarator<>`, `attribute<>`, `specifier<>`; the hole kinds
  `member`, `template`, `template_arguments`, `~${t:type}`; their
  hosts and shapes.
- Tests: `fragment-declarator`, `fragment-attribute`, `fragment-specifier`,
  `fragment-member-hole`, `fragment-member-hole-designator`,
  `fragment-template-id`, `fragment-template-id-empty-arguments`,
  `fragment-destructor-name`, `fragment-member-hole-wrong-member-fails-at-verify`.
- Mutations: a `member` hole filled by `identifier`; a template-id
  whose arguments are joined without separators.

**API-L1. `<slip/view.h>`, `<slip/fold.h>` and the flag removal, end to
end** (M; needs API-Q1, API-C3, API-E3, API-V4, API-V3, API-F3, API-F4, API-F5, API-D2; API-D3, API-D4a and API-D4b
for the full verdicts)
- Does: the headers of §10 as shipped L2; `remove_flag.cpp` as an
  example; the three forms as pipeline cases with `slip verify`.
- Tests: `tests/transform/flag/form1-static`, `…/form2-member-three-units`,
  `…/form2-blocked-by-escape`, `…/form2-failed-unit`,
  `…/form3-two-rounds`, `…/form3-written-blocks`,
  `…/form3-switch-object-stays-with-bool`, `…/unwrap-shadowing-keeps-braces`,
  `…/side-effect-refused`, `…/form3-other-switch-call-stays` (B3,
  first case), `…/form3-other-unit-constructor-false` (B3, second
  case), `…/form3-constructor-defined-nowhere`,
  `…/switch-construction-listed`, `…/is-constant-evaluated-kept` (B2),
  `…/form3-constructor-template-blocked`, `…/form3-inherited-constructors-blocked`,
  `…/form3-memset-this-unproved`, `…/while-true-not-unrolled`,
  `…/conditional-type-mismatch-not-cast`;
  `raw-zero-in-examples` covers the files.
- Mutations (of the L2 code, by the mutation harness): `simplify`
  emitting before the check pass completes; the dropped-region test
  removed (must give `buried`); `blocked` not contributed on refusal.
- STOP: any site where the example needs `text` or `cat`: that is a
  finding against this design; return it.

**API-L2. `<slip/refactor.h>`: `relocate_namespace` in L2** (M; needs
API-R1c, API-R2, API-E8, API-Q1, API-F2, M4-H1c; M4-EQ then compares it with the native
path)
- Does: §10.1 as shipped L2.
- Tests: `tests/transform/relocate/l2-equals-native` on the M4
  fixture and, in the corpus run, on the M4 subset of LLVM (equal edit
  sets, equal verdicts); `…/forward-declaration-stays`,
  `…/specialisation-of-dependency-template`, `…/using-directive-proved`,
  `…/using-directive-captures-qualified`, `…/nested-namespace-member-stays`,
  `…/member-with-ifndef-ndebug-stays`, `…/owned-operator-on-dependency-types-stays`,
  `…/operator-across-split-refused`, `…/refuse-only-where-it-stays`;
  and the refusal counts per cause of §6.6 reported on the corpus.
- STOP: a difference from the native path that is not a defect of
  one of them (then the two specify different things; return it).
- Cost: map time per unit within twice the native path's.

**API-P1. Scale** (M; needs API-R1c, API-E2a, API-F3, API-D1b)
- Does: counters and budgets for the tree, the bulk forms, reduce's
  solver, the list lowering and the spine (bytes per site, verify's
  added time) in the harness's performance track;
  the two-schedules determinism test on the corpus.
- STOP: any quadratic found: it is a defect of the package that owns
  it.

## 17. Beyond version 1

Named gaps, so that nobody finds them by surprise. None is needed by
§10. Revision 1 listed written types and template-id fragments here;
both are now in the core (§3.4, §5.2).

| Gap | Shown by | Needs |
|---|---|---|
| A `dependent_name` hole: an identifier a fragment declares to be looked up at instantiation | nothing in this document any more (11.2 is written without it); **out of version 1 by the coordinator's ruling** | an obligation for "resolves, in every instantiation, into this closed set"; WP-154's rule for dependent names |
| Derived constants for classes whose objects pass through `void *` or placement new (containers, allocators) | §9.3 rule 5's bans; most real classes | an escape analysis in the trusted base, or a per-class root assumption the user signs |
| **Sites in a dependent place, labelled instead of refused**: a non-dependent hole under a dependent expression accepted with the verdict qualified "for the database's specialisations" | §9.2 refuses (`unaligned`); library templates such as libc++'s are where it costs | a targeted review of the label's meaning; a rule for which dependent places can change their choice on the hole's value category or constant-ness |
| **Sites in template patterns with dependent content**: each site mapped into every specialisation's definition unit, with concrete hole types and a spine per specialisation | §9.2; a flag test round dependent code is refused in version 1 | Kiln: the node map from an instantiation to its pattern; spines per specialisation |
| A `macro` hole: a macro of the subject invoked in new code, spelled through the preprocessing record | §5.2 rule 4 | the invocation's expansion at the destination as an obligation |
| **Tier 2: edits at a macro's definition**, every expansion a voter (revision 1's package M1) | §4.6; 10.3's forwarding macros; the largest refusal cause of §6.6 | research, after M4 (the coordinator's ruling on Q10) |
| Proving a callee effect-free, so that a dropped operand may hold a call (`because_pure`) | §7.2 rule 4; 10.2's limits | KS8, and the trusted base's own version of it |
| Pack expansions as lists of their expanded elements | 10.3 | a design: what `remove` of "the third argument" means inside a pack |
| Lookup at a point ("what would this name find here") | R4, R5 and §6.4 qualify more than needed | Kiln |
| Removing a `using namespace old;` that nothing needs any more | §6.4 rule 5, §10.1 | a fact keyed by file: "some header this file includes declares a kept member" |
| Sharing a fact between two transforms of one run | §8.1 rule 1 | an explicit export, so that it is never by accident of a name |
| Entries with arguments; evaluation per declaration, memoised | §13.3 | KS2 to grow |
| Layout values with provenance, so a changed `sizeof` constant can be accepted instead of being a finding | §9.4 rule 2 | Kiln's digest fields |
| Derived assumptions other than "this variable is this constant" (a function always returns `v`; a parameter is always passed `v`) | form 3's cousins | a proof rule each, in the trusted base |
| Accepting named conversions (`static_cast<bool>`) as justified new code | §9.3 rule 8 | a rule in the trusted base |
| User-defined folds; `min`, `max` | none yet | reduce-side evaluation |
| A fresh-name generator with a hygiene guarantee | 11.1 and 11.7 if the chosen name clashes: today H1 refuses | a rule for uniqueness across units |
| Comments and blank lines as addressable trivia | list rule 6 is a fixed policy | a model of trivia |
| Directive-level edits other than includes (`#if` blocks, macro definitions) | [04](04-macros-and-configurations.md)'s research tracks | the preprocessing record as nodes |
| Guards over build configurations; a list seen differently by two configurations edited per configuration | [04](04-macros-and-configurations.md); `list_differs` | multiple configurations (M5) |
| Tier 3 (pasted, stringised) | §4.6 | research |

## 18. Open questions

For the operator. The four of revision 1 stand; review 1 changed how
three of them read.

1. **The verdicts.** §9 never reports a run that dropped or wrote code
   as `verified`. It is `verified-as-declared`: everything outside the
   edit sites is proved equal, node for node, and what the sites
   dropped or wrote is listed. Or `verified-under-assumption`: every
   drop was re-derived by the trusted base from the reviewed root
   assumptions and from derived constants it proved itself. An
   unproved derived assumption is shown as unproved and never counts
   as reviewed. Is that the statement wanted for a behaviour-changing
   transform? (The namespace migration is not one: it has no site and
   is plain `verified` or it fails.)
2. **Layout.** After review 1 the tool masks only the size, alignment
   and offsets of the classes the transform lists; a constant that
   changed *because of* the layout (`sizeof(Engine)` in an array
   bound) is a finding that a person must accept with an explicit
   declaration, until values carry provenance. That is stricter than
   revision 1's one reviewed block and will produce findings on real
   code. Is strict-first the right default?
3. **A round is a second evaluation of everything** (§8.6). Form 3
   needs exactly one, requested only when round 0 finds a candidate;
   and its proof needs the trusted base to look once more at the units
   that see the candidate's class. Acceptable?
4. **Operators across the split.** An operator or an implicit lookup
   (`begin`/`end`, `get`) that would stop being found is **refused at
   the site**, never rewritten, and an owned operator whose operand
   types all stay is kept in the old root by the library. The
   alternatives for what is still refused: write
   `ns::operator+(a, b)`, or add a using-declaration to the moved
   namespace (which §6.4's proof could cover). Which, if any, should
   the library offer?

Resolved by the coordinator in review 1, recorded so the answers are
in one place: (5) a specialisation of a dependency's template in owned
code is the dependency's entity and stays (§6.2); owned code already
in the destination was the one open item; WP-144 has landed and §6.2
takes it (revision 3). (6) The native
path is M4's product; L2 is its equality test. (7) The OR rule holds,
with three conditions (§8.4). (8) Two fold implementations and a
differential test (§9.3). (9) `inline namespace v0` stays. (10) M1 is
research after M4. (11) An interim is acceptable only where it is
sound (§7.5).

New, for the coordinator:

12. **The pre-image in verify.** The alignment needs spines from map
    (stored by the trusted base's code) and, for typed claims and
    derived constants, the pre-image tree of some units. Re-parse in
    verify, or store more in map? V2 of the trusted base (package
    API-D4a) is where it is decided; the document's cost table assumes
    re-parse for claims and storage for spines.
13. **`examined(e)` rests on the plan's include record.** Where does
    the plan get the includes of a unit that failed before
    preprocessing finished: a previous run's record, a dependency
    file, or "includes everything"? The design says the last; a
    better source makes closed-world edits survive more failures.

## 19. Designer's notes on review 1

Every blocker, must-fix and should-fix was accepted and is in the
text. Where each went:

| Finding | Where it is now |
|---|---|
| B1 whole-entity exemption | §9.2: sites, holes, the holed digest, the spine; §6.1: no hole for `requalify`, `spell`, `identifier`; §9.4: "or a shaped exemption" dropped |
| B2 fold with compile-time semantics; user-defined `&&` | §7.2 rule 1, §7.3, §9.3 rules 1 and 2; KS6 (a) to (c); `callee_of` on operators (§3.1) |
| B3 derived assumptions passing as reviewed; per-unit assumption | §9.3 rules 3 to 6; `expect_constant`; §8.6 and §10.2 (form 3 rewritten, both counterexamples) |
| MF1 side effects | §7.2 rule 4 |
| MF2 operators and implicit lookups | R6b, KR12, `stays` for operators |
| MF3 R5 and directives | R2(a), R5, §6.4 |
| MF4 list views | §4.5, §4.5.2 |
| MF5 `relocate_namespace` | §4.9 (`reopen`), §10.1, §6.6 |
| MF6 free-text waiver | §8.7, §9.2 rule 5 |
| MF7 unwrap lifetime | §9.2 rule 6 |
| MF8 layout masking | §9.4 |
| MF9 fragment lexical rule and parse | §5.2 rules 4, 5 and 8, §5.4 |
| MF10 package plan | §16 |
| MF11 evaluation order | §7.2 rule 7, KS5 |
| generality | §3.4, §5.2, §8.7, §11.2, §11.6, §11.7 |
| explicit fold effect | §7.3 |
| should-fixes | stance options §4.1; value category §4.3; precedence and token merging §4.3; mem-initialiser interim §7.5; `else` §4.5 rule 7; guard canonical form §8.2; `examined` §8.2; `prior` §8.6; memoised fold §7.2; macro in a drop §9.3 rule 7; fact scope §8.1; wrap §4.7; R3 §6.2; clause copies §5.1; switch construction §10.2 |

Notes where I would have chosen differently, or where the ruling has
a consequence the coordinator should see. In each the ruling is what
the text says.

1. **MF10, "L2 lacks F4".** True of revision 1, whose library tied a
   removal and an insertion in a group. With `reopen` the library uses
   no group, so L2 no longer needs F4 and the plan does not list it.
   If the coordinator wants it listed anyway nothing breaks; it would
   delay L2 by nothing, since F4 is in wave 3.
2. **MF10, "mark the shared V2 as trusted base".** Q8's answer (two
   implementations, no shared crate) removes the sharing. V2 is now
   the host's fold only and is marked for trusted-base *review* of its
   side-effect rule, because API-D4a implements the same rule a second
   time and the differential test compares them; the trusted code
   itself is in API-D4a. I think that is the stronger arrangement and it
   is what the ruling on Q8 implies, but it is not literally "V2 is
   trusted base".
3. **MF8 is stricter than I would have proposed**, and I kept it. A
   removed member in a class whose `sizeof` reaches any constant
   (very common: containers, `static_assert`s, arrays) now fails
   verification until a person declares each. The alternative I would
   put forward for a later revision, not this one: the trusted base
   recomputes each differing constant from the post-image and accepts
   it when its *expression* is unchanged and only layout inputs of
   listed classes differ, which needs the evaluator to report which
   layout queries a constant read (a small Kiln request), not full
   provenance. It is operator question 2.
4. **B2, "a decided condition choosing branch b".** I added two
   conditions the ruling did not name, because without them the claim
   is false: the `if` has no init-statement or declared condition (it
   would be dropped with no claim covering it), and the part not taken
   holds no label reachable from outside (`goto` into it, a `case` of
   an enclosing `switch`). And I left `for` and `do` out of the
   construct list: a decided `for` still runs its init-statement, and
   replacing a `do … while (false)` by its body changes what `break`
   and `continue` mean.
5. **MF4, an observer that makes no claim on a list has no vote.** The
   ruling says different preprocessing gives `list_differs`; that is
   implemented among observers that *claim*. An observer that sees the
   list differently and claims nothing cannot refuse, by the rule that
   is everywhere else (D11). Its protection is its own verification,
   which fails if the edit breaks its view. The alternative, every
   observer of a file reporting a view of every list in it, costs a
   view per list per observer for the whole corpus; I think verify is
   the right backstop, and say so here because it is a narrower
   reading than the ruling's words allow.
6. **MF3, the directive.** The proof is a token test (no identifier
   after the position is in the nominated namespace's destination set,
   unless it is a reference whose target is going there). It refuses
   to insert far more often than a lookup-based proof would: any file
   that uses a common identifier which the new root also declares
   gets qualification instead. That is the price of the ruling's "if
   it cannot be proved, do not insert", and I think it is right; the
   measured rate on LLVM is what would justify asking Kiln for lookup
   at a point.
7. **The verdict for flag removals will usually be
   `verified-as-declared`, not `verified-under-assumption`**: the
   switch object's construction is an unjustified drop by design
   (review 1's own finding), and `static_cast<bool>` is fragment text.
   That is the honest outcome under these rules. If the operator
   expects the stronger verdict for the common case, the two
   extensions that give it are in §17 (`because_pure`, named
   conversions).
8. **KS7 unnecessary, extents not opt-in, `ParenExpr` kept, `ParentMap`
   missing**: the reviewer was right on all four and the text is
   corrected (§5.4, §7.5, §15). I had written the opposite of the
   second from an old reading of Kiln's specification; the tree
   package's tests now include `tree-parenthesized-is-a-node`.
9. **Not checked by me**: `spec/landed/digest/WP-144.md` does not
   exist; WP-144 is `todo` under `docs/wp/`. §6.2 states what
   `spec/verify.md` §2.1 and `spec/digest.md` §3.4 settle and marks
   the rest open. (Revision 3: it has landed since, at `main`
   136cf1df, and §6.2 follows it.)

## 20. Designer's notes on review 2

Every accepted finding is in the text; the R-rule findings (MF4 to
MF9, MF12, and `stays`) are routed to design 09 by the coordinator's
ruling and §6 says so in a banner.

| Finding | Where it is now |
|---|---|
| Blocker 1, content of holes | §9.2 rule 5a (the copy ledger), rule 8, §9.3 rule 8; API-D1c's four `ledger-*` tests |
| Blocker 2, `while` decided `true` | §7.3, §9.3 rule 1: loops only for `false`; `co_await`/`co_yield`/`co_return`; H2's hidden object (§4.4) |
| Blocker 3, derived constants | §9.3 rule 5, rewritten; "proved within the database"; rule 7 for configuration-dependent constants; `class_view::open` in §10.2 |
| MF1 template patterns | §4.3 (`refusal::dependent`), §9.2 "Template patterns": **refused**, the lighter choice; the mapping is §17 |
| MF2 spine trust and cost | §9.2: tree digest, cross-check, smallest covering node, content-addressed, balanced Merkle |
| MF3 insert order | §4.5 rule 4; `edit_options::order` |
| MF10 WP-144 | §6.2, `expect_existing`, §10.1; API-R1a's STOP resolved |
| MF11 failed preprocessing | §8.2 rule 4 |
| should-fixes | macros §4.6; `keep_only` §10.2; `prior` order §8.6; V1's STOP §16; `override`'s list §3.4; default arguments §9.2 rule 9 |
| the four gaps of `xf_bool_to_enum` | §8.7 (allowed); §7.3 rule 4 (`because_same_value`, and why not across types); §4.3 (fixed); §10.3 (decided) |
| `dependent_name` | out of version 1; §11.2 rewritten with a generated visitor struct |

Where the ruling's words and the text differ, or a choice was mine:

1. **"Anything else is `unaligned`."** I read the ruling as three
   classes of site, not two: a justified claim shape; a *declared
   shape* (fully accounted, listed with its moved and duplicated
   copies, verdict as-declared); and anything not fully accounted
   (`unaligned`). Under-assumption needs every site in the first
   class. The stricter reading, every site that is not a justified
   claim is `unaligned`, would make `verified-as-declared` empty and
   fail every transform of §10.3 and §11 (a removed argument, an
   inserted attribute, a hoisted bound are none of them claims). If
   the stricter reading is what was meant, rule 5a's second class is
   the one sentence to delete.
2. **MF1: refused, not mapped.** The mapping needs a node map from
   each instantiation back to its pattern that Kiln does not expose,
   and a spine per specialisation per site. The refusal is exact and
   cheap. Its cost is real for LLVM (flag tests inside templates stay)
   and is the first thing I would revisit after wave 4.
3. **Blocker 3 bans the conversion, not the use.** Any conversion of a
   pointer to the class to `void *` or a byte pointer anywhere makes
   the constant unproved, which includes passing the object to a
   container's allocator-aware internals or to `operator new` by a
   placement form. That will leave many real constants unproved. It is
   what the ruling asks and I think it is right for version 1; a
   narrower rule would need an escape analysis in the trusted base.
4. **`for` with `v = false`.** The ruling allows `while`/`for` for
   `false`. I kept the condition that the `for` has no init-statement:
   a decided-false `for` still runs its init, and dropping the loop
   would drop it with no claim covering it.
5. **`because_same_value`** is the justification kind the ruling
   offered as an option; I added it for the same-type case only and
   wrote in §7.3 why the cross-type case (the reviewer's own
   transform) gets none.
6. **The callers' digests** (§10.3) are closed as a design: identity
   by declaration place. It is still a proposal to `spec/verify.md`,
   and API-D1b's STOP is now "this rule changes an existing verdict".
7. **V1's interim** is narrower than revision 2 implied: until KS5
   gives a non-manifest mode, a fold is trusted only where the mode
   provably cannot matter, and is null elsewhere. The trusted base's
   checker (API-D4a) has the same limit and the same rule.
8. **Not done here, by the ruling:** nothing in §6's rule table, in
   `insert_using_directive`'s proof or in `refactor::stays` was
   changed. The reference to 09's section number in the banner is a
   placeholder (`§‹rules›`) until 09 has one.

## 21. Designer's notes on review 3

All of review 3's findings were accepted by the coordinator and are in
the text. The package ids of §16 are **not renumbered** here: F1, F2
and V1 collide with design 09's, and one merged list follows the M4
review. API-D1a to API-D1c, API-D4a and API-D4b are held until this revision's §9
passes.

| Finding | Where it is now |
|---|---|
| Blocker 1, derived constants | §9.3 rule 5: in from bytes, out to bytes, placement new; every instantiated body, library included; statics constant-initialised; the "proved" label |
| Blocker 2, `because_same_value` | §7.3 table and rule 4; §9.3 rule 1; §9.2 rule 5 (the absorbed conversion) |
| MF1 ledger | §9.2 rule 5a (a) rebuilt files, (b) every materialisation, (c) multiplicity with containment |
| MF2 listing | §9.2 rule 7: every landed piece; `raw` attributed |
| MF3 spine | §9.2: authentication tree, depth rule, the three ties, tree fallback, re-parse budget |
| MF4 dependent | §4.3 (instantiation-dependent, any landed piece, any templated entity); §9.2 "Templated entities" |
| MF5 merging | §10.3; API-D1b's `alignment-changed-function-merge-not-verified` |
| should-fixes | merged list sites §9.2 rules 1 and 5a; the label §9.3 rule 5; aggregates in every observer; first declaration §10.3; `do`/`while` §7.3 |

Choices that were mine:

1. **Specialisations are compared, not refused** (MF4): holed at the
   pattern's sites, found by extent, with a spine per specialisation.
   It rests on instantiated nodes keeping their pattern's written
   extent, which I have not verified in Kiln: request KS9, and a STOP
   in API-D1b whose fallback is the refusal.
2. **"Byte writes to storage holding a `C`" is a ban on placement
   new**, by the argument in the rule: with both conversion bans in
   force it is the only remaining way for byte-reachable storage to
   hold a `C`. Together the bans make a flag in any class kept in a
   standard container unproved. §17 has the way out (an escape
   analysis, or a signed root assumption per class).
3. **`do`/`while` decided false** has one more condition than the
   review gave: no `break` or `continue` bound to the loop in the
   body, since unwrapping rebinds them.
4. **The re-parse budget's default** (the larger of 16 units and 1%)
   is a guess to be measured in API-D1b.
5. **The spine roughly doubles** (two hashes per sibling): 2.6 kB per
   site before sharing.

## 22. Designer's notes on review 4, and the alignment with 09

All of review 4's findings were accepted and are in the text, with the
coordinator's rulings.

| Finding | Where it is now |
|---|---|
| Blocker 1, a dependent place | §4.3; §9.2 "Templated entities, the place": `unaligned` by the trusted base; H1 run by it for statement sites; labelling in §17 |
| MF1 `extern template` | §9.3 rule 5, "what is scanned": an undefined function |
| MF2 more ways out | §9.3 rule 5: `asm` operands, variadic arguments, `dynamic_cast<void *>`, bit-cast and launder as node kinds; "a ban on these constructs" |
| MF3 copy sources | §9.2, the spine: reaches every copy source inside a site; others read from the post-image |
| ties, insertions | §9.2: outermost written node of equal extent; an insertion is covered only strictly inside |
| 5a(a) rendering | §9.2 rule 5a: `glue` pieces recorded by reduce; pre-image content hash |
| budgets, storage | §9.2: `verify.specialisation_budget`; roots and key in every shard, the body in one; §13 agrees |
| §10.3 | created entities' keys; "within the database" |
| small items | union membership through instantiated classes; 5a(b) per specialisation; a specialisation on one side only; `[[no_unique_address]]`; splices; value representation |
| KS9 | §15: a contract sentence and a test; the DAG consequence in §9.2 (hash by position) |
| 09 | the banner of §6 (linked); §9.2 rule 1 (wraps and paired directives are not sites); §16.1 |

Choices that were mine:

1. **API-D4a no longer needs API-D1c or V4.** To be released now it has to
   stand alone, so it is the trusted base's claim checker and its
   evaluator only; "every site is a claim shape" and the verdict moved
   to API-D4b, which now needs API-D4a, API-D1c, V4 and Q1.
2. **F1 moved to wave 2**, behind M4-F2. If the coordinator wants an
   API package on facts in wave 1, F1's header and `spec/api.md` text
   can be cut ahead of its host half.
3. **A site inside a pack expansion is `unaligned`** in every
   specialisation that expands it more than once: the consequence of
   hashing by position and the third tie. Fail-closed; relaxing it
   needs a rule for "the same hole `k` times".
4. **The specialisation budget's default (256 per site)** is a guess,
   like the re-parse budget.
5. **`glue` pieces** are a small addition to the edit-set format. They
   belong with M4-F1's insertion format if 09's wraps need the same
   separating spaces; I have not checked that against 09 §5.4.
6. **The waves are earliest waves**, not seat assignments; several are
   wider than six.
