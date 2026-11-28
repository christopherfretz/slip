# 08 — The transform API, version 1: structure, fragments, facts

Status: **design (2026-11-28)**, not a specification. It is the design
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
(§17).

## 1. The decisions

| # | Decision | Where |
|---|---|---|
| D1 | **One written tree, not a query per construct.** Every written node (declaration, statement, expression, clause, reference) has a `syntax`, a parent, and named `part`s. `is_if`, `condition_of` and their kind are L2. | §3 |
| D2 | **Five edit verbs on nodes**: `replace`, `remove`, `insert`, `reorder`, `requalify`, and two stances, `keep` and `refuse`. Unwrap and wrap are not verbs: they are `replace` with a copy, and the host's checks follow the *category* of what lands, not the name of a function. | §4 |
| D3 | **List edits are lowered in reduce**, not in map: a list operation is a claim on (list, element), so that two observers, two transforms or two guards removing neighbours give one correct byte edit. | §4.5 |
| D4 | **A failed precondition is `errc::refused` with an open `refusal` reason**, thrown at the call, with no effect. L2 catches it to fall back or to block a group; uncaught, it fails the run. Bulk forms record a `refuse` stance and a report instead of throwing. | §4.2 |
| D5 | **A fragment is a string-literal template argument with typed holes and no free identifier.** Every name in new code is a hole, filled by `spell` (an entity) or `identifier` (data). So nothing in a fragment is ever looked up, anywhere. | §5 |
| D6 | **What "does not compile" honestly covers**: hole count and kinds, balanced brackets and the no-free-identifier rule when the transform is compiled; the grammar when the transform is loaded, before any subject is parsed; meaning only at the destination, by the post-image parse and obligations. | §5.4 |
| D7 | **Requalification is `spell` at a reference, made exact under the run's declared relocations**, with variants chosen in reduce by guards. `requalify(refs)` is its bulk form. The rule set is fixed and conservative; verification proves it. | §6 |
| D8 | **Values are host-side** (`class value`); `constant_value_of(e, assumptions)` folds under **site assumptions** (this expression has this value). The residual expression is **L2**, built from the fold, `children_of` and `replace` with copies. | §7 |
| D9 | **`access_of` is one step and closed-world**: anything not recognised is `other`, which a transform must treat as an escape. | §7.4 |
| D10 | **Facts are named, keyed by entity key, folded by a host monoid; `holds` of a fact nobody contributed to is false.** A contribution may itself be a guard, which makes boolean facts a stratified fixed point solved in reduce with one parse. | §8 |
| D11 | **Same edit from several observers: the guards OR. A transform that needs AND says so with a fact.** That is version 0's rule (an observer that does not claim does not vote) carried to guards. | §8.4 |
| D12 | **Groups are named by an entity** (`group_of(e, tag)`), so they span translation units; a guard on any member is a guard on the group. | §8.5 |
| D13 | **A `reduce` entry and rounds exist, and are the last resort**: guarded alternatives first, guard-valued contributions second, a round only when *what to edit* is discovered in another unit. Rounds re-run map on the unchanged pre-image; only the last round's edits count. | §8.6 |
| D14 | **Verification: both answers of 07 §5, staged.** Stage 1: structural edits declare their own site, and the trusted base checks *carried code* (what was copied means what it meant) and lists what was dropped. Stage 2: each drop carries its fold claim, re-evaluated by the trusted base. A normalising walk of the pre-image is rejected. | §9 |
| D15 | **A layout change is one line**, `expect_layout_changed(class, why)`; the units that differ only through that class are reported as one reviewed block, never as plain `verified`. | §9.4 |
| D16 | **Version 1 stays in `inline namespace v0`.** Every addition is additive, `spec/api.md` §8.1 rule 4 reserves a new namespace for a change that breaks a promise, and none does. "Version 1" is an API level: `__slip_lib_meta` is raised, and each feature has a macro. | §14 |

Rejected, each where it is discussed: a primitive per example
(`replace_by_branch`, `unwrap`, `wrap`, `remove_argument`); fragments as
token sequences that are parsed only where they land; fragments whose
own names are looked up at their definition; a lookup simulation inside
`spell`; a residual-expression primitive; `get_fact` in map within a
round; an order among observers; a normalising verifier.

## 2. The shape of the core

**The test for a primitive.** A function is in L1 only if it needs
something a transform cannot have: the subject's model (a query), the
effect channel (an edit, a fact, a report, a declared change), or a
check that must not be skippable (hoisting, separators, categories). A
function that can be written over the others is L2, however common. The
one exception is cost: a bulk form may be primitive when the loop it
replaces would run a hundred thousand host calls per translation unit,
and then a conformance test states that it equals the loop.

**Layers after this design.**

| Layer | Holds | Changes how |
|---|---|---|
| L0 | `__slip_*` operations over the one host call | with the host; private |
| L1 `<slip/meta.h>` | handles, the written tree, values and folds, code and fragments, the five verbs, facts and guards, declared changes | `spec/api.md`, feature macros |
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
consteval bool is_clause(info);     // a mem-initialiser, a base-specifier, a capture, a template argument, a handler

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
  member_initializer, base_specifier, capture, template_argument,
};
enum class part : unsigned {        // open
  none = 0,
  // one node
  condition, then_branch, else_branch, body, init, increment, callee, object, left, right,
  operand, initializer, target, name,
  // lists
  arguments, parameters, statements, members, bases, member_initializers, enumerators,
  captures, template_arguments, template_parameters, declarators, specifiers, qualifiers,
};
enum class op : unsigned { none = 0, logical_not, logical_and, logical_or, equal, not_equal,
                           address_of, dereference, comma, assign, other };   // open

consteval syntax syntax_of(info node);
consteval op     operator_of(info expression);            // `none` for what has no operator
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
   `callee_of`, `type_entity_of`), never walked.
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
   inside a node or (null) in the unit. **Why primitive:** it is the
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
"types" in version 1; written types as nodes are §17.

**Why primitive:** all are the model. `variables_of`,
`references_into` and `references_within` could be written as filters
over `nodes_of` and `references_to`; they are primitive for cost (§13)
and each has a conformance case that compares it with the filter.
`is_dependency` is the trusted base's own judgement
(`spec/verify.md` §2.1), given to the transform so that the two cannot
differ.

## 4. Structural edits

### 4.1 The verbs

```cpp
struct edit_options {           // extensible
  group atomic = {};
  std::string_view note = {};
  guard when = {};              // §8; the default guard is "always"
};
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
consteval void keep(info node, std::string_view why);
consteval void refuse(info node, std::string_view why);

consteval code copy(info owner, part list);   // the elements of a list, as a sequence (§5.1)
```

Version 0's `replace(range, code, options)` stays as it is: it is the
form with no structure and no check but `is_editable`, and it is what
the verbs lower to.

| The brief's primitive | Is written | Why it is, or is not, a verb |
|---|---|---|
| remove a statement | `remove(s)` | verb: needs the list lowering of §4.5 and the checks of §4.3 |
| remove a list element with its separator | `remove(element)` | the same verb; the element's `part_of` says which list |
| unwrap a block | `replace(s, copy(block, part::statements))` | **not a verb**: the hoisting checks (§4.4) belong to *statements landing in a sequence*, which also happens on `insert` and on a fragment with a `statements` hole. A function `unwrap` would check one of three doors |
| replace a node by a node, or by a copy | `replace(n, copy(m))` | verb: version 0's `replace` given a node, with the category and type checks of §4.3 |
| reorder a list | `reorder(owner, part, order)` | verb: `order[i]` is the index of the element that goes to place `i`. It could be written as `replace` of each element by a copy of another; it is a verb so that separators, comments and a simultaneous `remove` in the same list are handled in one place (§4.5) |
| wrap `f(x)` as `g(f(x))` | `replace(call, expression<"${g}(${x})">(spell(g), copy(call)))` | **not a verb**: it is `replace` with a code that copies the node it replaces. The host recognises that shape and records it as a wrap (§4.7), which lifts version 0's limit (`spec/api.md` §7.1 rule 3a) |
| insert | `insert(position, code)` | verb: reserved by version 0; needs separators and the checks of §4.3 and §4.4 |
| stances | `keep(n, why)`, `refuse(n, why)` | verbs: version 0's claim stances (`spec/edits.md` §4) given to transforms. `keep`: "I examined this and it must stay as it is", which objects to another's edit of it; `refuse`: "this needs an edit I cannot make", which is a finding of the run |

### 4.2 The error model

```cpp
enum class errc : unsigned { /* version 0's six, */ refused = 7 };
enum class refusal : unsigned {     // open
  none = 0, macro_body, pasted, crossing, directive, not_owned, rebuilt,
  shadowing, lifetime, jump, category, separator, type, other,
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
5. Rejected: a `can_replace(…)` query beside each verb (two functions
   to keep equal, and the check is the costly part); returning a status
   from verbs (a transform that ignores it has edited approximately in
   its own mind; an exception cannot be ignored silently).

### 4.3 Preconditions common to all verbs

| Check | Fails with | Notes |
|---|---|---|
| the node has an extent, tier 0 or 1, in an owned file | `macro_body`, `pasted`, `crossing`, `not_owned` | §4.6 |
| no preprocessor directive lies inside the bytes the edit will delete or move, except inside a copied node | `directive` | an `#if` inside a removed argument list would be removed with it |
| the node is not one the compiler rebuilt (a rewritten operator, a defaulted comparison's synthesised call) | `rebuilt` | it has no written form to edit |
| **category**: what lands fits the place. An expression place takes `expression`; a statement place takes `statement`, or `statements` if the place is an element of a statement sequence; a list place takes an element of that list's kind; a declaration place takes `declaration` or `declarations` | `category` | `raw` code (§5.1) is accepted anywhere and counted |
| **type**, when an expression is replaced by exactly one copy of an expression or by a literal: the type of the new one is the type of the old, after the lvalue-to-rvalue conversion if the old one was converted | `type` | a fragment's type is not known in map; it is an obligation at the destination (§9.2) |
| **precedence**: never fails. The host puts parentheses round an expression fill when its outermost operator binds less tightly than its place requires, and only then. `raw` fills in expression holes are always parenthesised | — | the place's requirement comes from the parent node, or from the fragment's parse |

### 4.4 Statements landing in a sequence: the hoisting checks

When code of category `statements` (or one `statement` that is a
declaration) lands as elements of a statement sequence `S`, and it
contains **copies of statements that were in a nested scope** `B` (a
block, a branch), the host checks the following. `N` is the set of
names declared directly in the copied statements (variables, structured
bindings, local types and aliases, using-declarations).

| | Check | Fails with |
|---|---|---|
| H1 | no identifier of `N` occurs as an identifier token in `S` outside `B` (the expanded token stream, so a macro's tokens count), nor names a parameter of the function when `S` is its body, nor a declaration in the condition or init-statement of the statement `S` is the body of | `shadowing` |
| H2 | no object declared in the copied statements has a non-trivial destructor, and no reference there extends a temporary that has one, unless the landing is at the end of `S` | `lifetime` |
| H3 | if `N` is not empty: `S` is not the body of a `switch`, and no label lies in `S` | `jump` |
| H4 | the copied statements hold no using-directive | `shadowing` |

H1 is the operator's requirement (07 §2.1): shadowing on unwrap is
**detected and diagnosed, not fixed**. It is a token check and not a
lookup: it refuses some unwraps that would have been right (the same
identifier used for a member after `.`), and never accepts one that
changes what a name means, including a dependent name in a template,
which no lookup at the pin could decide. A scope's end is the end of
`S`, so nothing outside `S` can be affected. Names *used* in the copied
statements resolve as before: `S` encloses `B`, and H1 says nothing in
`S` declares a name that `B`'s own declarations hid.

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
`template_parameters` or `declarators` of an owner.

**The problem that makes this primitive.** Removing argument 2 is "the
bytes of the argument and the comma before it". Removing arguments 1
and 2 by two such byte edits overlaps or leaves a comma, depending on
which comma each took. The two removals may come from two observers,
two transforms, or one transform under two guards that reduce decides.
No lowering in map is right for all of these.

**So map records list claims, not byte edits.** A list claim is (the
list's place: its owner's extent and the part; the element's extent;
the operation: remove, replace, insert at a position, or the list's
permutation; the guard; the group). Reduce, after guards are decided
(§8) and equal claims collapsed, lowers each list once:

1. Removed elements form runs. A run that does not reach the end is
   deleted from the start of its first element to the start of the next
   kept element. A run that reaches the end is deleted from the end of
   the last kept element before it to the end of its last element.
2. If no element remains, the list's interior is deleted, and with it
   the **introducer** of a list that has one: the `:` of a
   mem-initialiser list or of a base clause. Brackets stay (`f()`,
   `[]`, `<>`). An enumeration, a class body and a block may become
   empty.
3. An inserted element takes a separator from the list's kind (`,` and
   a space, or a new line with the indentation of its neighbour for
   statements and members) and, when the list had no element, its
   introducer.
4. A permutation rewrites the interior: the elements in the new order,
   each a copy by reference (edits inside an element are carried,
   `spec/api.md` §7.1 rule 3), the separators and the comments between
   them kept in their places. A permutation and a removal in one list
   compose (the permutation is applied to what remains). Two different
   permutations of one list are `divergent`.
5. A statement or member that is alone on its lines goes with its
   lines; a comment on the same line after it goes with it; comments on
   the lines before it stay.
6. **An optional part** is removed with what introduces it: `remove`
   of an `else_branch` takes the `else`; of an `initializer`, its `=`
   or its brackets; of a default argument, its `=`. The introducer
   must be a plain token of the node's tier (`separator` otherwise).
7. What comes out is ordinary version 0 edits, one per run, and then
   version 0's rules apply unchanged (overlap, buried, carried).

Preconditions, in map: the element's separator tokens are plain tokens
of the same tier as the element (`separator` otherwise: a comma that
comes from a macro, `__VA_OPT__`); the directive rule of §4.3; a
parameter may be removed only at a declaration (its uses are the
transform's business); a removed base, capture or enumerator is removed
as written and what its absence breaks is found by the post-image
parse.

A single `remove` of one statement lowers to one edit; the claim form
costs nothing extra there. Removal of a declarator in `int a, b;` is
the same mechanism on `declarators`; when no declarator remains the
whole declaration goes.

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
| from a macro's body (tier 2) | **version 1.0: refused**, `macro_body`. **Staged (package M1):** edited at the definition when the node's tokens are a contiguous run of the replacement list that holds no `#` or `##` operand and only whole parameter uses; then every expansion of that definition, in every observer, is a voter, and the edit applies only if all agree (the same node, the same edit). One expansion that disagrees, or an expansion in a file the run does not own a view of, refuses it |
| pasted or stringised (tier 3) | `pasted` |

`requalify` and `spell` follow the same table. For the namespace
migration this is the measured case: [04](04-macros-and-configurations.md)
puts most references in LLVM at tiers 0 and 1, and tier 2 is the
research track that package M1 turns into the definition edit.

### 4.7 Wrap, and copies of the replaced node

`replace(n, c)` where `c` holds exactly one `copy(n)` is a **wrap**:
the edit says what goes round `n`, not what goes instead of it. Reduce
keeps a wrap as (prefix, the node, suffix). Consequences:

- a wrap and an edit *properly inside* `n` compose (version 0 already);
- a wrap and a copy of `n` elsewhere compose: the copy carries the
  inside of `n`, not the wrap (the wrap is of that place);
- a wrap and one plain replacement of exactly `n` compose: the
  replacement is what is wrapped. This is the case version 0 rejects;
- two different wraps of one node are `divergent`: nothing orders
  them. A transform that wants `h(g(f(x)))` writes it as one.

**Why not a verb:** the meaning is fully in `replace` and `copy`; the
host only has to stop treating the shape as a conflict.

### 4.8 Layout

A copy keeps its bytes. When a copy of whole lines lands at another
indentation (an unwrapped block), apply re-indents it: the leading
white space of each line that begins between tokens is shifted by the
difference of the two places' indentations. Lines that begin inside a
token (a raw string, a block comment) are not touched. It is staged
(package E6); before it lands an unwrapped block keeps its inner
indentation, which is ugly and correct.

## 5. New code: categories, literals, fragments

### 5.1 A code value has a category

```cpp
enum class category : unsigned {    // open
  raw = 0, expression, statement, statements, declaration, declarations, type, name, arguments,
  specifier,
};
consteval category category_of(code);
consteval code literal(value);              // §7.1: a boolean, an integer or a string, as a literal
consteval code copy(info owner, part list); // the elements of a list
```

| Made by | Category |
|---|---|
| `copy(node)` | the node's: `expression`, `statement`, `declaration`; a clause or a reference copies as `raw` unless it is an argument (`expression`) or names a type (`type`) |
| `copy(owner, part)` | `statements`, `declarations` or `arguments`, by the list |
| `spell(e)` | `name`; it fills an expression, type, namespace or name hole |
| `identifier(s)` | `name` |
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

replace(call, expression<"${g}(${x})">(spell(g), copy(call)));
replace(e,    expression<"static_cast<bool>(${x})">(copy(kept)));
insert(after(block), declaration<"namespace ${ns:namespace} { ${m:declaration} }">(spell(ns), copy(member)));
replace(s,    statement<";">());
```

1. The text is a string literal as a template argument (`fixed_text` is
   a structural class; Kiln has class-type template parameters at the
   pin). It is a value of the transform's compilation, so it can be
   examined when the transform is compiled, and it cannot be assembled
   at run time: **there is no way to make a fragment from a `std::string`**.
2. **A hole** is `${name}` or `${name:kind}`. Kinds: `expression` (the
   default), `type`, `namespace`, `name` (an identifier being declared,
   or a member name after `.` or `->`), `statement`, `statements`,
   `declaration`, `declarations`, `arguments`. A hole name may occur
   more than once; each occurrence gets the same fill. Fills are given
   in the order of each name's first occurrence.
3. **A fill is a `code`**, or a sequence of `code` for `arguments`,
   `statements` and `declarations`. Nothing converts implicitly: an
   `info` is not a fill, because `spell(e)` (name it) and `copy(n)`
   (carry its text) are different requests and the transform must say
   which. What each kind accepts:

   | Hole kind | Accepts |
   |---|---|
   | `expression` | category `expression` (a copy, a literal, a fragment), `name` from `spell` |
   | `type` | category `type`, `name` from `spell` of a type |
   | `namespace` | `spell` of a namespace |
   | `name` | `identifier(s)` |
   | `statement`, `statements`, `declaration`, `declarations`, `arguments` | the same category, or its singular |

   Any hole also accepts `raw`, counted. A fill of the wrong category
   throws `invalid_argument` when the fragment is made.
4. **No free identifier.** Outside holes, the text may hold keywords,
   literals, operators and punctuation, and nothing else: an identifier
   that is not a keyword is ill-formed. So `std::move(${x})` is not a
   fragment; `expression<"${move}(${x})">(spell(std_move), copy(x))` is,
   with `std_move` from `lookup("std::move")`. This is the rule that
   makes binding trivial to state: **a fragment has no names of its
   own**, so there is nothing to look up at its definition, at the
   destination or anywhere. Every name arrives through `spell`, which
   is checked at the place it lands (`spec/api.md` §7.2, the spelled
   obligation), or through `identifier`, which is data.
5. A new local name (`identifier("tmp")` in a `name` hole) is a
   declaration like any other at its landing: the hoisting checks of
   §4.4 apply when it lands in a sequence, and the post-image parse
   sees a redeclaration. Version 1 has no fresh-name generator;
   uniqueness is the transform's to choose and the host's to check.
6. The result's category is the template's. A `statement` fragment
   whose text is several statements is ill-formed (write
   `${a:statements}` holes inside a compound, or make two).
7. A `name` hole that occurs again in the same fragment is, there, a
   use of the name it declared (`${m:name}` as a parameter and then as
   an argument, §11.1).
8. A fifth template, `specifier<"noexcept">()`, makes one keyword
   specifier or qualifier for the lists of package E7 (§11.3).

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
| holes well-formed; hole count equals fill count; a sequence fill only for a list hole; brackets balanced; no free identifier | **the transform is compiled** | `consteval` code in `<slip/meta.h>` over the text, ending in `static_assert`. A real compile error at the fragment, with the hole or the identifier named |
| the text is an expression, statement, declaration or type of the grammar | **the transform is loaded**, before any subject is parsed | the host parses each fragment once as a pattern: a synthesised template in which a `type` hole is a type parameter, an `expression` hole a parameter of dependent type, a `namespace` hole a declared namespace, a `statement` hole a call of a dependent name, a `name` hole a fresh identifier. Kiln's parser runs on an in-memory buffer (the source manager takes virtual files at the pin). The same parse gives each hole's required precedence (§4.3) |
| the fills' categories | the fragment is made (a run) | §5.2 rule 3; `invalid_argument` |
| the code means something where it lands: types, overloads, access, that a spelled name denotes its entity | **the destination**, by `slip verify` | the post-image must parse in every observer; each spelled piece has its obligation; each copy its carried-code obligation (§9.2) |

The honest limit: a fragment can be grammatical and wrong in every
place it lands (`${a} + ${b}` with two pointers), and nothing before
the destination can know, because the fills are values of a run and
the place has the subject's types. What the design guarantees is the
order of failure: shape at compile, grammar at load, meaning at
verify, and **never an applied edit that did not pass the last**.

Finding the fragments at load: the host walks the transform's
translation unit for specialisations of the four templates and reads
their text argument (whether Kiln at the pin lists a template's
specialisations with their arguments is to check in package C3; if not,
it is request KS7). A fragment first instantiated inside a transform's
own template, during a run, is parsed then, once, and an ill-formed one
fails the job, not a site.

## 6. Requalification

### 6.1 The decision

01 §9.2 wrote `cat(spell(parent_of(target)), "::")` because `spell`
could not be asked the real question: *what must be written here so
that this name denotes what it denoted, after the run's relocations?*
Version 1 makes `spell` answer that, and adds nothing else to the
vocabulary but the bulk form:

```cpp
consteval void requalify(std::span<const info> references, edit_options = {});
// for each reference r, in effect:
//   replace(extent_of(r), spell(referent_of(r)), options)
// with the differences of §6.3.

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
entries (target stays or moves, context stays or moves), and ADL adds
the associated entities' guards to the conditions, not to the count.

The rules, in order. `W` is the name as written, `E` its referent.

| | Rule |
|---|---|
| R1 | **Dependency files are never edited**, and a reference in one is skipped silently: it is not ours and, since rules rename owned entities only, what it denotes does not move. |
| R2 | **Keep `W` when it still denotes `E`.** `W` is kept when, in the valuation at hand, (a) every component of `W`'s qualifier names a namespace or class whose post-image name is its name now, or `W` is unqualified and was found in a scope that is still an enclosing scope of the context after the run; and (b) the conflict test R5 passes. A kept reference under every valuation is no edit at all. |
| R3 | **Map the qualifier.** Otherwise, if `W` is qualified, each component is replaced by the post-image spelling of what it named; a leading `::` is kept if written and not added. `legacy::x::T` becomes `acme::x::T` when `T` moves. |
| R4 | **Qualify what the context left behind.** If `W` is unqualified, found by ordinary lookup in a namespace that will no longer enclose the context (the use moves to `acme`, the target stays in `legacy`; or the reverse), `W` becomes the shortest qualified name that denotes `E` from the context after the run by version 0's spelling rule (`spec/api.md` §7.2: a sibling's name or the fully qualified one). |
| R5 | **The destination's names.** An unqualified `W` whose context moves into a namespace `D` is kept only if no namespace on the new enclosing chain that was not on the old one declares `W`'s identifier, *in any observer*. The host records, per shard, the identifiers declared in each destination namespace of a declared relocation (`D` and the namespaces inside it that correspond to a nested path), reduce unions them, and the decision list has the entry "declared there". If the identifier is declared there, R4's spelling is used. This is the two-view case: `acme` already exists, a dependency declares `acme::Foo`, and an unqualified `Foo` that meant `::Foo` or `legacy::Foo` would now find it. |
| R6 | **ADL.** A reference found by argument-dependent lookup (`how_found` is `adl` or `both`) is kept when the callee's namespace and every associated namespace of the call (Kiln records the set, §18.7 of its `spec/ast.md`) move together or stay together. Otherwise a function name is qualified by R4 (which turns ADL off for that call; the callee is fixed, and the verifier checks it is the same function), and **an operator is refused**: `refuse` stance, report at the site. Rewriting `a + b` as `ns::operator+(a, b)` is a different edit, and a transform that wants it writes it. |
| R7 | **Members, injected names, built-ins** (`how_found` is `member`, `injected`, `builtin`): kept; a qualified member name `a.legacy::B::f()` has its qualifier mapped by R3. |
| R8 | **Macros**: §4.6. A reference at tier 2 or beyond that needs an edit is refused and reported. One that needs none in every valuation is kept silently. |
| R9 | **Dependent names.** A name in a template pattern that has no single referent is spelled per the rule that WP-154 settles for the trusted base; until then a dependent name that needs an edit under some valuation is refused and reported. |

**No lookup simulation.** R2 to R6 are sufficient conditions computed
from what Kiln recorded when it resolved the name (the scope it was
found in, the using-directive it came through, the ADL set), and from
the declared relocations. They do not re-run lookup in an imagined
post-image, and where they cannot be sure they qualify. The proof is
not the rules: every spelled piece has version 0's obligation ("the
name at this place denotes this entity"), checked by `slip verify` in
the real post-image. A rule that is wrong produces a finding, not a
wrong program that verified. A lookup-at-a-point facility in Kiln
would let R4 and R5 qualify less; it is §17, not a need.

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
variant's guard is conjoined with it.

### 6.4 The motivating case, point by point

| Requirement of the brief | How it is met |
|---|---|
| dependencies keep using the old root | R1; and `expect_relocated` moves owned entities only, as the trusted base's rule does |
| the new root is already used by dependencies | `namespace_in` names it; R5 handles its names; blocks of the new name already exist and the rename of an owned block joins them |
| some dependencies never migrate | their entities stay; R4 qualifies uses of them from moved code (`legacy::Dep`) |
| two-view namespaces | a `legacy` block in owned code holding a declaration of a dependency's entity (a forward declaration, a specialisation of its template) is split by L2 (§10.1): the member stays under the old name. Which members stay is a fold, so the split is guarded |
| every use resolves as before, ADL included | R6 for the edit; the spelled obligation and the unit digests for the proof |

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

1. `constant_value_of(e)` is the value of `e` as a constant expression
   of the subject, or null. The subject's rules, the subject's
   evaluator (Kiln's Oven on the subject's own unit).
2. **An assumption is about a site**: "this expression node has this
   value". `assume(a, e, v)` returns `a` with that added.
   `constant_value_of(e, a)` evaluates `e` with each assumed node
   inside it taken as its value, **without evaluating it**.
3. **Why sites and not predicates.** 07 wrote
   `assuming(call_to(Switch::isOn, flag), true)`: a predicate over
   calls. A predicate needs a language (which calls, on which objects,
   with which arguments), and the host would own it. Sites need none:
   the transform finds the calls with the queries it already has
   (`calls_to`, the tree, `constant_value_of` of the constructor's
   argument) and assumes each. Every pattern a predicate language could
   express is a loop in L3, and so is every one it could not.
4. `may_have_side_effects(e, a)` is true unless the host can show that
   evaluating `e` under `a` writes nothing, calls nothing it cannot see
   through, throws nothing and reads no volatile object. An assumed
   node counts as its value: it is not evaluated, so it has no effect.
   Sub-expressions the assumption makes unevaluated (the right of
   `true || f()`) do not count. Conservative: `true` is always a
   permitted answer.
5. `assume` throws `wrong_kind` for a non-expression, and
   `invalid_argument` if the value's type is not the expression's after
   conversion to a prvalue. Assuming two values for one node is
   `invalid_argument`.

**The residual is L2.** 07 asked for "the expression that remains".
There is no such primitive: `<slip/fold.h>` (§10.2) walks the
expression top-down with `constant_value_of`, `operator_of` and
`child_of`, and replaces a node by a copy of the operand that remains
or by `literal(v)`. It assembles nothing: what remains is a copy of
what was written. A primitive `residual_of` was rejected because *which*
simplifications are wanted is policy (drop `true &&`, or also fold
`x == x`? keep a decided `while (true)`?), and policy that lives in the
host can only be changed by a release.

### 7.3 Use in the reference transforms

Form 3 of 07 needs "the initialiser is `true` under the flag's
assumption, whatever its shape": that is
`constant_value_of(init, a)` with every `isOn()` call on the flag
assumed. It needs "`fast_ && n_ > 0` becomes `n_ > 0`": that is
`fold::simplify` with each read of `fast_` assumed `true`.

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
| Statement tree: syntax, parts, children | **kept at the pin** | the statement nodes and their child links; the host builds the parent map in one walk (Kiln has none) |
| Statement extents | **request KR10**; interim at the pin | a statement has a start location only. Interim: the extent from the first and last expanded tokens of its children plus the `;` that follows, exact or null. KR10 makes it exact for all |
| `else`, `(`, `)` of statements | not needed: the verbs take nodes, not keywords | |
| Expression tree and extents | **kept at the pin** | the written extents of Kiln's `spec/ast.md` §21 (KE1), exact or none |
| Declarations, declarators, enumerators, parameters, init-captures | **kept at the pin** | declaration extents (§19 there) |
| Clauses: mem-initialisers, base-specifiers, template arguments, simple captures; the `:` introducers | **request KR11**; interim for mem-initialisers | the nodes exist (a constructor's initialisers with a written index and a location); their ranges do not. Interim: a mem-initialiser's extent from its target's name token to its initialiser's last token, exact or null |
| Constructions | **kept at the pin** | the four construction nodes, a variable's initialiser and its style, a constructor's initialisers |
| `how_found`, ADL sets, using-directive provenance | **kept at the pin** | the written-reference table (§18 there), all stages landed |
| `type_entity_of`, `variables_of`, `template_of`, `is_constructor`, `is_data_member` | **kept at the pin** | the type and declaration tables |
| `constant_value_of(e)` | **kept at the pin**, with **request KS5** | `eval_const` is public and needs the semantic state that built the unit. KS5 asks for the contract that the state may be retained and queried after the unit is finished |
| `constant_value_of(e, a)` | **request KS6**; interim at the pin | no override hook exists. Interim, in the host: a structural fold over `!`, `&&`, `\|\|`, `?:`, `==`, `!=`, parentheses and conversions to `bool`, with assumed nodes as leaves and `try_fold` on subtrees that hold no assumed node; null beyond that. It is exact where it answers. KS6 gives the general fold |
| `may_have_side_effects` | **request KS8**; interim at the pin | Kiln's check is crate-private. Interim, in the host: syntactic and conservative (any call that is not of a `constexpr` function with a visible body, any assignment, increment, `new`, `delete`, `throw`, volatile read: true) |
| `access_of` | **kept at the pin** | the implicit-cast chain above the node, the parent map, lambda capture records |
| Destructor triviality (H2) | **kept at the pin**, to confirm in package E3 | class data |
| The expanded tokens of a range (H1) | **kept at the pin** | the token stream and expansion records already used by version 0's ranges |
| Parsing a fragment in isolation | **kept at the pin** | parser entry points over a preprocessor; virtual files in the source manager |
| The specialisations of a template in the transform unit | **to check**; else **request KS7** | §5.4 |
| Lookup at a point; written types as nodes | **not at the pin, not requested for version 1** | §17 |

Nothing in this table is "not possible". Two things are possible only
conservatively until a request lands (the general fold, side effects),
and the interim answers are sound by being null or `true`.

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

1. A fact is declared as a `constexpr` object: a name and a fold. The
   name is its identity across translation units and across transforms
   of one run; a library prefixes its own (`slip.refactor.…`). Two
   declarations of one name with different folds fail the run when it
   is planned.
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
```

1. A guard is an opaque value. A transform builds it and cannot test
   it: there is no conversion to `bool`. In the host it is a node of a
   hash-consed DAG; equal guards are one node.
2. **`holds(k)` is true exactly when `k` has at least one contribution
   and its fold is true.** For `any_of` that is the fold. For `all_of`
   it is the rule 07 §4 asked for: `all_of` over nothing is *not* true.
   A class with no constructor definition in any unit does not "have
   every constructor naming the flag".
3. So `!holds(k)` is true when nobody contributed. A transform that
   means "contributed, and false" writes `contributed(k) && !holds(k)`.
   Both are needed: "nobody objected" (`!holds(blocked[m])`) wants the
   first reading and is the common one.
4. **`examined_everywhere()`** is true when every observer of the plan
   ran the transform to its end. An observer that failed to parse, hit
   a budget or threw is a unit that may hold a use nobody saw (07
   §2.2); a guard that says "nobody objected" is only as good as this
   atom, so a closed-world edit conjoins it. It is a host atom because
   only the driver knows the plan.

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
   never made**. It is not a `keep`, not a refusal, not a finding;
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
observer that does not claim a site does not vote. This is D11.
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
template <class F> consteval std::vector<entity_key> keys_of(const fact<F>&);
consteval bool folded(fact_key<all_of>);   consteval bool folded(fact_key<any_of>);
consteval long long folded(fact_key<sum>); consteval std::vector<entity_key> folded(fact_key<key_set>);
// in transform() and reduce():
consteval unsigned round();                               // 0, 1, …
consteval void request_round(std::string_view why);
// in transform(), round 1 and later:
template <class F> consteval std::vector<entity_key> prior_keys(const fact<F>&);
consteval bool prior(fact_key<all_of>);  consteval bool prior(fact_key<any_of>);
consteval info find(entity_key);                          // this unit's entity for a key, or null
```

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
4. `prior` and `prior_keys` are host calls, so they are in the
   evaluation's trace: a memoised evaluation (§13.3) is reused in round
   `n` only if the prior facts it read are unchanged.
5. **Determinism.** Each round is a pure function of (sources,
   transform, options, the folded facts of the round before). The fold
   is order-independent. So the whole run is, for any number of
   workers and any shard layout.
6. In round 0, `prior_keys` is empty and `prior` is false.

Form 3 of 07 is the case for a round, and §10.2 uses one: a
translation unit that only *reads* `fast_` cannot know that some
constructor elsewhere makes it a copy of the flag, and guarding an
edit at every read of every `bool` member of the codebase is not an
answer. Its `reduce` requests the round only if round 0 found a
candidate, so a run with no form 3 costs one map.

### 8.7 Declared changes carry guards

```cpp
struct declare_options { guard when = {}; };    // extensible
consteval void expect_changed(info node, std::string_view why, declare_options);
consteval void expect_removed(info entity, std::string_view why, declare_options = {});
consteval void expect_created(info prospective_entity, std::string_view why, declare_options = {});
consteval void expect_layout_changed(info class_entity, std::string_view why, declare_options = {});
consteval void expect_assumed(assumptions, std::string_view why);
consteval info prospective(info scope, std::string_view identifier);
```

A declaration under a false guard was not made, as an edit. So "the
member is removed" is declared by every observer under the guard of the
removal, and exists exactly when the removal does. `expect_changed`
accepts any node in version 1 (version 0: a reference or an
expression). `prospective(scope, id)` is a handle for an entity the run
will create: it can be spelled, and `expect_created` declares it; the
spelled obligation then checks that the name denotes the entity
declared at the created place. §9 says what each declaration lets the
verifier accept.

## 9. Verification of transforms that change behaviour

This section proposes changes to `spec/verify.md`. It does not make
them. Every package that implements one is marked **trusted base** in
§16.

### 9.1 The decision

07 §5 offered two answers. **Both, staged, and the second in a
different form than 07 sketched.**

- **Stage 1: declared changes with a shape.** A structural edit
  declares its own site changed, and the *shape* of the change is the
  edit itself: this was copied there, that was dropped, this literal
  and this fragment are new. The trusted base checks what can be
  checked without trusting the transform: **what was copied means what
  it meant.** What was dropped, and why, is listed for review.
- **Stage 2: justified drops.** Each drop carries the transform's
  claim: "this condition is `true` under these assumptions and
  evaluating it does nothing". The trusted base re-evaluates the claim
  itself, with Kiln's evaluator, on the pre-image. The run's
  assumptions are declared once (`expect_assumed`) and are the one
  thing a person reviews.
- **Rejected: normalising the pre-image and requiring equality.** The
  verifier would have to reproduce the transform's choices: unwrap or
  keep the braces, drop `true &&` or not, remove an empty `if` or leave
  `;`. Either the normaliser is told the choices (then it checks the
  shape, which is stage 1) or it has a canonical form that both sides
  are reduced to (then "equal" means equal modulo blocks and
  lifetimes, which is a weaker and far more intricate claim than the
  digests make today). Stage 2 gets the same strength, "the program is
  the one you get by assuming the flag is on", from a per-drop check
  that is small enough to be trusted.

### 9.2 Stage 1: carried code

Today `changed f` lets the verifier accept any difference in `f`
(`spec/verify.md` §2.2). Proposed instead for sites edited by the
verbs of §4:

1. **The edit set is the declaration.** For each accepted edit made by
   a verb on a node, the trusted base derives, from the edit set and
   not from the transform, an exemption for the smallest enclosing
   entity, of kind *shaped*. No `expect_changed` is written for it;
   the edit's `note` is the reason shown.
2. **Carried-code obligation.** For every `copy` piece of an accepted
   edit, in every observer that sees both ends: the node at the landing
   extent in the post-image has the same **node digest** as the node at
   the source extent in the pre-image, the same type and the same value
   category. The node digest is the trusted base's digest of a subtree:
   its shape, and for each name in it the key of what it denotes. A
   local declared outside the subtree is identified by the place of its
   declaring name, mapped through the edit set. Edits *inside* the
   copied node (carried edits) are accounted for by their own
   obligations: the comparison skips their extents on both sides.
3. **Replacement obligation.** When an expression node is replaced, the
   node at the landing has the type and value category of the node
   replaced, unless the edit's note declares otherwise. This is what
   makes `fast_ && n` to `n` with an `int n` a finding and not a silent
   change of type (and why `fold.h` writes the cast).
4. **Literal obligation.** A `literal(v)` piece lands as a constant of
   that value and type.
5. **Spelled obligation**: version 0's, unchanged; it also covers every
   variant reduce chose (§6.2).
6. **What is not covered is listed**: per shaped exemption, the report
   has the dropped extents (pre-image bytes that no copy carries) and
   the new code that is not a copy, a spelling or a literal (fragment
   text). That list is the review.
7. **The verdict.** A unit whose only differences are inside shaped
   exemptions whose obligations all hold is **`verified-as-declared`**,
   a verdict distinct from `verified`. A run is never reported as
   plain `verified` when it dropped code. Everything outside the
   exemptions is compared as today.

Pre-image node digests are computed in map, by the trusted base's
digest code, for the extents the shard's edits copy. An observer that
lacks one re-parses its pre-image in verify.

Why this is sound without trusting the transform: an attacker's or a
buggy transform's worst case under stage 1 is a drop that should not
have been one, and every drop is listed with its bytes. It cannot make
a kept statement mean something else: that is an obligation failure in
some observer.

### 9.3 Stage 2: justified drops

```cpp
expect_assumed(a, "the flag fast_path has shipped");
```

1. `expect_assumed(a, why)` adds the sites of `a` and their values to
   the run's declared assumptions (a new list of `Declared`): place,
   value, reason. They are shown first in the report. An assumed site
   in a unit where the trusted base finds no expression of that type
   at that place is a finding.
2. A drop made under an assumption records its **fold claim** with the
   edit: the dropped node's place, and either "its value is `v`" or
   "it is unevaluated when the node at this place is `v`". `fold.h`
   does not write claims: the host attaches them when a verb drops a
   node for which the transform asked `constant_value_of(n, a)` in
   this evaluation and got a value. (A transform that drops without
   having asked gets a stage 1 drop.)
3. The trusted base, per observer, re-evaluates each claim on the
   pre-image with Kiln's evaluator and the declared assumptions, and
   its own side-effect check. A claim that does not hold is a
   finding. A drop whose claim holds is **justified** and leaves the
   review list.
4. A unit whose drops are all justified is `verified-under-assumption`
   (naming the assumptions' reasons). Unjustified drops keep it at
   `verified-as-declared`.

Stage 2 needs KS6 for the general case and can start on the interim
fold (§7.5), which is the same code in the host and in the trusted
base only by being a shared, separately reviewed crate.

### 9.4 Removed entities and layout

`expect_removed(e, why)` adds `e` to `Declared.removed` (the list
exists, `spec/verify.md` §2). Proposed check: the entity is in no
post-image unit; every pre-image reference to it lies inside a dropped
extent or a shaped exemption; nothing else differs.

A removed data member changes the layout of its class, and every unit
that depends on the layout has a different digest.

```cpp
expect_layout_changed(parent_of(m), "flag member removed", {.when = go});
```

That is the one line. It adds the class to a new list
`Declared.layout`. Proposed handling:

1. **Stage 1.** A unit whose differences are confined to digest fields
   that depend on the layout of a listed class (its size, alignment,
   member offsets, the same for classes that contain it or derive from
   it, and constants computed from them) is put in that class's
   **layout cone**. The report shows the cone as one block: the class,
   the reason, the number of units and of entities, and the entities
   outside the compilation database's own code that are in it (those
   are the ones a person must think about: a dependency's template
   instantiated over the class). It is one review, not one per unit.
   The verdict is `verified-as-declared`.
2. Whether a difference is "confined to layout" needs the digest to
   keep layout-dependent fields apart from the rest. Proposed: a second
   shape hash per unit that masks them (KQ1's field list says which
   they are). Two units equal under the masked hash and different
   under the full one differ by layout only.
3. **What it does not prove**, stated in the report whenever the list
   is not empty: nothing that reads the object's bytes without naming
   the member is seen (`memcpy`, serialisation, `offsetof` written in
   a macro the run does not own, another binary's expectation). 07
   §2.3's limit stands; the tool's part is to show the cone and say
   this.
4. **Later (§17):** layout values with provenance from Kiln ("this
   constant is `sizeof(Engine)`"), so that the post-image's value can
   be checked against the declared change instead of masked.

### 9.5 What changes in `spec/verify.md`, in one list

For the coordinator; each is a package of §16.

| Change | Section there |
|---|---|
| `Declared` gains guards' *results* only: reduce writes the declared changes whose guards held; the trusted base never evaluates a guard | §2 |
| shaped exemptions derived from the edit set; `verified-as-declared` | §2.2, §3 |
| node digests; carried-code, replacement and literal obligations | §10 (beside the spelled obligation) |
| `Declared.assumptions`, fold claims, `verified-under-assumption` | new |
| `Declared.removed` checked as above; `Declared.created` for `prospective` entities | §2 |
| `Declared.layout`, the masked hash, the cone report | new |
| the namespace rule's `kept` entries may come from a transform (`expect_kept`), not only from `slip declare` | §2.1, §2.3 |

## 10. The reference transforms, in full

All code in this section is against the names of §3 to §8 and was
checked for syntax as said at the top. L2 headers are ordinary C++ over
`<slip/meta.h>`; nothing in them is privileged.

**The count.** `text`: 0. `cat`: 0. `copy(range)`: 0. `source_text_of`:
0. The strings that remain are not code: the names given to `lookup`
(transform parameters, from `-D`), fact names, report messages, the
new namespace's identifier (a parameter, through `identifier`), and
four fragment texts, which hold keywords and punctuation only:
`static_cast<bool>(${x})`, `;`, `namespace ${ns:namespace} {
${member:declaration} }`, `using namespace ${ns:namespace};`.

### 10.1 The namespace migration (01 §9.2)

`<slip/view.h>`, shared by all the transforms below:

```cpp
// <slip/view.h> (L2): names for shapes of the written tree. Ordinary C++ over <slip/meta.h>.
#pragma once
#include <slip/meta.h>
#include <algorithm>

namespace slip::view {

consteval bool is(info node, syntax s) { return node && syntax_of(node) == s; }
consteval bool is_if(info node) { return is(node, syntax::if_statement); }
consteval bool is_block(info node) { return is(node, syntax::compound); }
consteval bool is_logical(info e, op o) { return is(e, syntax::binary) && operator_of(e) == o; }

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

// The mem-initialiser of constructor definition `ctor` for `member`, or null.
consteval info member_initializer_for(info ctor, info member) {
  for (info clause : children_of(ctor, part::member_initializers))
    if (referent_of(child_of(clause, part::target)) == member) return clause;
  return {};
}

consteval void sort_unique(std::vector<info> &v) {
  std::ranges::sort(v);
  v.erase(std::unique(v.begin(), v.end()), v.end());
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

// Some observer sees a declaration of the entity in a file the run may not edit.
inline constexpr fact<any_of> declared_by_a_dependency{"slip.refactor.declared_by_a_dependency"};

// An entity stays where it is if a dependency declares it, or if it specialises a template that
// stays: decided by the fold over every observer, never by one translation unit.
consteval guard stays(info entity) {
  guard g = holds(declared_by_a_dependency[entity]);
  if (info primary = template_of(entity)) g = g || holds(declared_by_a_dependency[primary]);
  return g;
}

struct block_plan {
  guard any_moves = never();
  std::vector<info> members = {};   // the members of the block and of the blocks nested in it
};

// Walks one `namespace old { ... }` block, as written. Contributes what this unit knows of each
// member and declares each one that stays.
consteval void survey(info block, block_plan &plan) {
  for (info member : children_of(block, part::members)) {
    if (view::is(member, syntax::namespace_definition)) { survey(member, plan); continue; }
    info e = entity_of(member);
    if (!e) continue;                 // a using-directive, a static_assert: nothing of its own
    plan.any_moves = plan.any_moves || !stays(e);
    plan.members.push_back(member);
  }
}

consteval void relocate_namespace(relocation r) {
  for (info old_ns : lookup(r.from)) {
    if (!is_namespace(old_ns)) continue;
    info root = parent_of(old_ns);
    info new_ns = namespace_in(root, r.to);
    guard complete = examined_everywhere();   // a unit that failed may hold a declaration nobody saw

    // 1. The declared change: owned members of `old` are members of `new`. One line.
    expect_relocated(old_ns, root, r.to, {.when = complete});

    // 2. What each unit knows that the others need: which members a dependency declares.
    for (info e : members_of(old_ns)) {
      contribute(declared_by_a_dependency[e], is_dependency(e));
      expect_kept(e, "a dependency declares it", {.when = stays(e)});
    }

    // 3. Each owned block. It is renamed if any member moves; a member that stays leaves it
    //    for a block of the old name, put after it.
    for (info block : declarations_of(old_ns)) {
      if (!is_editable(name_range_of(block))) continue;
      block_plan plan;
      survey(block, plan);
      guard renamed = plan.any_moves && complete;
      replace(name_range_of(block), identifier(r.to), {.note = "namespace relocated", .when = renamed});
      for (info member : plan.members) {
        info e = entity_of(member);
        edit_options split{.atomic = group_of(e, "stays"), .when = renamed && stays(e)};
        try {
          remove(member, split);
          insert(after(block),
                 declaration<"namespace ${ns:namespace} { ${member:declaration} }">(spell(parent_of(e)), copy(member)),
                 split);
        } catch (const error &x) {
          if (x.code() != errc::refused) throw;
          refuse(block, "a member that stays cannot be taken out: " + x.message());
        }
      }
    }

    // 4. Every written name the relocation can touch: one that denotes something inside `old`,
    //    and one written inside it (it may now find a member of `new` that a dependency declares).
    requalify(references_into(old_ns), {.when = complete});
    requalify(references_within(old_ns), {.when = complete});

    // 5. `using namespace old;` in owned code: both views are wanted after the run.
    for (info use : references_to(old_ns)) {
      info directive = parent_node_of(use);
      if (!view::is(directive, syntax::using_directive)) continue;
      if (!is_editable(extent_of(directive))) continue;
      insert(after(directive), declaration<"using namespace ${ns:namespace};">(spell(new_ns)),
             {.note = "the new root's view", .when = complete});
    }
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
  does and contributes; `stays(e)` is the guard; the split of the block
  and the spelling of every use (§6.2) follow it. All observers of a
  header write the same edits under the same guards, so they collapse.
- **A specialisation of a dependency's template stays** in the old
  namespace (`template_of`). The trusted base's rule must agree; today
  it judges by where the declaration is. That is an open question
  (§18).
- **The rules of §6.2 do the per-reference work**; the library has no
  case analysis on `how_found`. 01 §9.2's `switch` is gone, with its
  `cat`.
- **Not handled, and reported or found by verification, not papered
  over:** an operator found by ADL across the split (R6: refused at the
  site); a member that stays and whose move after the block breaks an
  order dependence (the post-image does not parse: a finding);
  namespace aliases of the old root (left; the alias still names
  `legacy`, and uses through it are requalified by R3); a subject older
  than C++17 when a nested member stays (the nested-namespace
  definition does not parse there; the transform would write the
  nested blocks one fragment per level).
- **Against the native path.** `relocate_namespace` in Rust and this
  transform must produce the same edit set on the M4 corpus; package
  L2 makes that the test. Where they differ, one is wrong, and the
  verifier says which.

### 10.2 Remove a feature flag (07 §2), the three forms

`<slip/fold.h>`:

```cpp
// <slip/fold.h> (L2): leave the residual of code under an assumption. Ordinary C++ over
// <slip/meta.h>; it writes no code of its own but one cast and one null statement, both fragments.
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

// `e` becomes its part `kept`; `gone` is evaluated no more.
consteval bool keep_only(info e, info kept, info gone, pass &p) {
  p.dropped.push_back(gone);
  if (!walk(kept, p)) return false;
  if (!p.emit) return true;
  try {
    replace(e, copy(kept), p.o);
  } catch (const error &x) {       // `b && n` is a bool and `n` need not be
    if (x.code() != errc::refused || x.why() != refusal::type) throw;
    replace(e, expression<"static_cast<bool>(${x})">(copy(kept)), p.o);
  }
  return true;
}

// Top-down over an expression. False where something that must go may have a side effect.
consteval bool walk(info e, pass &p) {
  if (value v = constant_value_of(e, p.a)) {
    if (constant_value_of(e)) return true;                 // constant without the assumption: not ours
    if (may_have_side_effects(e, p.a)) return false;
    if (p.emit) replace(e, literal(v), p.o);
    p.dropped.push_back(e);
    return true;
  }
  if (view::is_logical(e, op::logical_and) || view::is_logical(e, op::logical_or)) {
    bool unit = operator_of(e) == op::logical_and;         // the value that leaves the other operand
    info l = child_of(e, part::left), r = child_of(e, part::right);
    if (is_neutral(l, p.a, unit)) return keep_only(e, r, l, p);
    if (is_neutral(r, p.a, unit)) return keep_only(e, l, r, p);
  }
  if (view::is(e, syntax::conditional)) {
    info c = child_of(e, part::condition);
    if (value v = constant_value_of(c, p.a); v && is_boolean(v)) {
      if (may_have_side_effects(c, p.a)) return false;
      p.dropped.push_back(c);
      bool on = as_boolean(v);
      return keep_only(e, child_of(e, on ? part::then_branch : part::else_branch),
                       child_of(e, on ? part::else_branch : part::then_branch), p);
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
      if (p.emit) replace_by_branch(s, child_of(s, on ? part::then_branch : part::else_branch), p.o);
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
#include <slip/fold.h>
#include <slip/meta.h>
#include <slip/view.h>
#if !defined(__slip_lib_meta_tree) || !defined(__slip_lib_meta_facts) || !defined(__slip_lib_meta_rounds)
#error "this transform needs the written tree, facts and rounds"
#endif

using namespace slip;

namespace {

constexpr fact<all_of> names_flag{"flag.names_flag"};      // every initialisation of the switch object names FLAG
constexpr fact<any_of> blocked{"flag.blocked"};            // some use could not be handled
constexpr fact<all_of> always_true{"flag.always_true"};    // every constructor gives the bool `true` under the assumption
constexpr fact<all_of> always_false{"flag.always_false"};
constexpr std::string_view why = "the flag " FLAG " has shipped";

// ---- the switch objects: forms 1 and 2 -----------------------------------------------------

// `init` is the written initialiser of a switch object, or null.
consteval bool names_the_flag(info init) {
  if (!view::is(init, syntax::construction)) return false;
  auto args = arguments_as_written(init);
  if (args.size() != 1) return false;
  value v = constant_value_of(args[0]);
  return v && is_string(v) && as_string(v) == FLAG;
}

// What this unit sees of how `x` is initialised. A unit that sees no initialisation says nothing.
consteval void witness(info x) {
  info written = {};
  for (info d : declarations_of(x))
    if (info i = child_of(d, part::initializer)) written = i;
  if (!is_data_member(x)) {
    for (info d : declarations_of(x))
      if (is_definition(d)) contribute(names_flag[x], names_the_flag(written));
    return;
  }
  for (info c : members_of(parent_of(x))) {
    if (!is_constructor(c)) continue;
    for (info d : declarations_of(c)) {
      if (!is_definition(d)) continue;
      info clause = view::member_initializer_for(d, x);
      contribute(names_flag[x], names_the_flag(clause ? child_of(clause, part::initializer) : written));
    }
  }
}

// The member whose mem-initialiser `test` is part of, if it is one of `copies` (sorted); else null.
consteval info copied_into(info test, const std::vector<info> &copies) {
  info clause = parent_node_of(view::full_expression_of(test));
  if (!view::is(clause, syntax::member_initializer)) return {};
  info m = referent_of(child_of(clause, part::target));
  return std::ranges::binary_search(copies, m) ? m : info{};
}

// `copies`: the bools form 3 removes in this round. A test inside the initialiser of one goes with
// that initialiser, so it is not edited here, and `x` stays if the bool does.
consteval void remove_switch_object(info x, info is_on, const std::vector<info> &copies) {
  guard go = holds(names_flag[x]) && !holds(blocked[x]) && examined_everywhere();
  edit_options o{.atomic = group_of(x, "remove-flag"), .note = why, .when = go};
  assumptions a;
  std::vector<info> tests, clauses;
  bool ok = true;
  for (info r : references_to(x)) {
    info p = parent_node_of(r);
    if (info test = view::call_on(r, is_on)) {
      if (info m = copied_into(test, copies)) {
        contribute(blocked[x], holds(blocked[m]));
        continue;
      }
      a = assume(a, test, constant(VALUE));
      tests.push_back(test);
    } else if (view::is(p, syntax::member_initializer) && part_of(r) == part::target) {
      clauses.push_back(p);
    } else {
      report(r, severity::review, "the flag object is used for more than its test; it stays");
      ok = false;
    }
  }
  witness(x);
  try {
    if (ok && fold::simplify(tests, a, o)) {
      for (info c : clauses) remove(c, o);
      for (info d : declarations_of(x)) remove(d, o);
      expect_removed(x, why, {.when = go});
      if (is_data_member(x)) expect_layout_changed(parent_of(x), why, {.when = go});
      expect_assumed(a, why);
      return;
    }
  } catch (const error &e) {
    if (e.code() != errc::refused) throw;
    report(x, severity::review, "the flag object stays: " + e.message());
  }
  contribute(blocked[x], true);
}

// ---- the bools copied from the flag: form 3 --------------------------------------------------

struct flag_tests {
  assumptions a;                    // every test of the flag this unit sees gives VALUE
  std::vector<info> tests = {};
  std::vector<guard> needs = {};    // what must hold elsewhere for tests[i] to be a test of FLAG
};

consteval flag_tests tests_of_the_flag(info is_on) {
  flag_tests t;
  for (info call : calls_to(is_on)) {
    info object = view::object_of_call(call);
    guard need = never();
    if (view::is(object, syntax::construction)) {
      if (names_the_flag(object)) need = always();
    } else if (view::is(object, syntax::name)) {
      info x = referent_of(child_of(object, part::name));
      if (is_variable(x) && !is_parameter(x)) need = holds(names_flag[x]);
    }
    t.a = assume(t.a, call, constant(VALUE));
    t.tests.push_back(call);
    t.needs.push_back(need);
  }
  return t;
}

// Under what the initialiser `init` is the constant `want`.
consteval guard gives(info init, bool want, const flag_tests &t) {
  value v = init ? constant_value_of(init, t.a) : value{};
  if (!v || !is_boolean(v) || as_boolean(v) != want || may_have_side_effects(init, t.a)) return never();
  guard g = always();
  for (std::size_t i = 0; i < t.tests.size(); ++i)
    if (view::within(t.tests[i], init)) g = g && t.needs[i];
  return g;
}

// Round 0. Every bool member a constructor of this unit initialises from the flag is a candidate.
consteval void gather_copies(const flag_tests &t) {
  std::vector<info> members;
  for (info test : t.tests) {
    info clause = parent_node_of(view::full_expression_of(test));
    if (view::is(clause, syntax::member_initializer)) members.push_back(referent_of(child_of(clause, part::target)));
  }
  view::sort_unique(members);
  for (info m : members) {
    info written = {};
    for (info d : declarations_of(m))
      if (info i = child_of(d, part::initializer)) written = i;
    for (info c : members_of(parent_of(m))) {
      if (!is_constructor(c)) continue;
      for (info d : declarations_of(c)) {
        if (!is_definition(d)) continue;
        info clause = view::member_initializer_for(d, m);
        info init = clause ? child_of(clause, part::initializer) : written;
        contribute(always_true[m], gives(init, true, t));
        contribute(always_false[m], gives(init, false, t));
      }
    }
  }
}

// Round 1. `m` is `constant` after every constructor, in every unit that defines one.
consteval void remove_constant_member(info m, bool constant_value, const flag_tests &t) {
  guard go = !holds(blocked[m]) && examined_everywhere();
  edit_options o{.atomic = group_of(m, "remove-flag"), .note = why, .when = go};
  assumptions a = t.a;
  std::vector<info> reads, clauses;
  bool ok = true;
  for (info r : references_to(m)) {
    info p = parent_node_of(r);
    if (view::is(p, syntax::member_initializer) && part_of(r) == part::target) {
      clauses.push_back(p);
    } else if (is_expression(p) && access_of(p) == access::read) {
      a = assume(a, p, constant(constant_value));
      reads.push_back(p);
    } else {
      report(r, severity::review, "written, or it escapes: the member stays");
      ok = false;
    }
  }
  for (info c : clauses)             // the initialiser goes with the member: it must do nothing else
    if (may_have_side_effects(child_of(c, part::initializer), t.a)) {
      report(c, severity::review, "the initialiser may have a side effect");
      ok = false;
    }
  try {
    if (ok && fold::simplify(reads, a, o)) {
      for (info c : clauses) remove(c, o);
      for (info d : declarations_of(m)) remove(d, o);
      expect_removed(m, why, {.when = go});
      expect_layout_changed(parent_of(m), why, {.when = go});
      expect_assumed(a, why);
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
    flag_tests t = tests_of_the_flag(is_on);
    if (round() == 0) gather_copies(t);

    std::vector<info> now_true, now_false, copies;       // empty in round 0
    for (entity_key k : prior_keys(always_true))
      if (info m = find(k); m && prior(always_true[k])) now_true.push_back(m);
    for (entity_key k : prior_keys(always_false))
      if (info m = find(k); m && prior(always_false[k])) now_false.push_back(m);
    copies.insert(copies.end(), now_true.begin(), now_true.end());
    copies.insert(copies.end(), now_false.begin(), now_false.end());
    view::sort_unique(copies);

    for (info cls : lookup(SWITCH))
      for (info x : variables_of(cls))
        if (!is_parameter(x)) remove_switch_object(x, is_on, copies);
    for (info m : now_true) remove_constant_member(m, true, t);
    for (info m : now_false) remove_constant_member(m, false, t);
  }
}

// Once per round, after the fold. A second round only if the first found a copied bool.
consteval void reduce() {
  if (round() != 0) return;
  for (entity_key k : keys_of(always_true))
    if (folded(always_true[k])) return request_round("a bool is a copy of the flag");
  for (entity_key k : keys_of(always_false))
    if (folded(always_false[k])) return request_round("a bool is a copy of the flag");
}
```

How it meets 07, form by form:

- **Form 1.** `variables_of(Switch)` finds `fast_path`; `witness`
  contributes `true` (its initialiser names the flag); the one
  reference is a test; `simplify` finds the `if` decided, and
  `replace_by_branch` replaces it by `copy(then, part::statements)`.
  The hoisting checks pass (the `if` is the last statement of the
  body, so `Renderer r(s)` keeps its lifetime; no name of the block
  occurs outside it). The declaration is removed. The result is 07's
  "after", byte for byte but for the block's indentation (§4.8).
- **Form 2.** `resize.cpp` sees no constructor: it contributes nothing
  to `names_flag[fast_path_]` and writes its edit (the `if` is decided
  false and has no `else`: removed) under `go`. `widget.cpp`
  contributes `true`, removes the mem-initialiser (the list lowering
  keeps `: size_(0)`), and writes its own edit. Every observer of
  `widget.h` writes the same removal of the member. The group
  `group_of(fast_path_, "remove-flag")` is one group across the three
  shards. A third unit that takes `&w.fast_path_` contributes
  `blocked`, and nothing of the group applies. A unit that fails to
  parse makes `examined_everywhere()` false: the same.
- **Form 3.** Round 0: `gather_copies` contributes, for `fast_`,
  `always()` from the first constructor (the temporary names the
  flag) and `holds(names_flag[g_fast_path])` from the second: whether
  `fast_` is always true depends on whether every initialisation of
  `g_fast_path` names the flag, which a third unit may know. Reduce
  solves it (§8.3) and `reduce()` requests round 1. Round 1: every
  unit that sees `Engine` finds `fast_` by `find`, assumes each read
  `true`, and `simplify` leaves `stepFast()` and `n_ > 0`; a write or
  an escape anywhere blocks. The test `g_fast_path.isOn()` inside the
  initialiser that goes is not edited by the switch-object code, and
  `g_fast_path` stays if `fast_` does:
  `contribute(blocked[x], holds(blocked[m]))`.

Limits, stated: a bool initialised by a default member initialiser
alone is not found as a candidate; a delegating constructor makes the
member not a flag (it has no initialiser of its own: `false`); a
public member is safe to remove only as far as the compilation
database reaches (07 §2.3), which the layout cone (§9.4) shows and does
not prove; a test that is the condition of a `while` is left as a
literal, not unrolled.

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
    guard go = !holds(blocked[f]) && examined_everywhere();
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
query with nothing new. **What it still lacks**, each an exact gap:

| Gap | Why | Where it goes |
|---|---|---|
| the virtual family: an override must change with what it overrides, across units | no query gives the functions a function overrides. With `overrides_of(f)` the join is the pattern above with `group_of(root_of_family)` | package Q5 (`overrides_of`, kept at the pin to confirm) |
| pointer-to-function and `std::function` uses | the function is named without being called; the transform reports and blocks. Rewriting the *type* at the use needs written types as nodes | §17 |
| a forwarding template (`std::forward<Args>(args)...` into the function) | the call is dependent in the pattern; the transform sees instantiations' callees but the argument is a pack expansion, one written node for many arguments | refused at the site today (`category`); a design question for packs, §17 |
| a macro that forwards arguments | tier 2 | package M1, then it works where the macro's body holds the call whole |
| adding a parameter with a default *value computed per call site* | composes: `insert(back_of(call, part::arguments), expression<…>)` | nothing |
| reordering | composes: `reorder(d, part::parameters, order)` and the same on each call, with the side-effect check when arguments are evaluated in a different order | nothing |

## 11. Generality: transforms nobody asked for

Five transforms unlike 07's and unlike each other. Each is a sketch at
L3 that was checked for syntax like §10; each says what it composes
from, or the gap.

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
helper is spelled before it exists, and the spelled obligation checks
each use against the created declaration), a whole-run fact, and the
rule that equal claims from many observers are one (every observer
"creates" the same file; one file is created). **The gap:**
`create_file` and `require_include` are reserved by version 0 and not
designed here beyond their signatures; an include is a directive, not
a fragment, and where it goes among the others is a policy of its own.
Package G1.

### 11.2 Virtual dispatch becomes `std::variant` and `visit`

A closed hierarchy `Shape { Circle, Square }` with `virtual double
area()` becomes `using Shape = std::variant<Circle, Square>` and
`std::visit`.

**What composes:** the closed world: each unit contributes
`contribute(derived[base], cls)` (a `key_set` fact) for every
base-specifier clause it sees, found by `references_to(base)` whose
parent is a `base_specifier`; a round gives every unit the full set;
`examined_everywhere()` guards it. Each call `p->area()` is
`replace(call, expression<"${visit}(${f}, ${object})">(…))`, a wrap of
the object. Removing `virtual`, the base clause and the base class are
list removals and `expect_removed`.

**The exact gaps:** (1) the declarations `Shape *p`, `unique_ptr<Shape>`
must change type, and a type as written is not a node in version 1
(§17: written types); (2) the alias needs a template-id built from a
list of spelled types: a `type` fragment with a template-name hole and
an `arguments` hole of types, which §5.2 does not have (§17); (3) the
visitor is a lambda per call or an overload set generated once: the
second is 11.1's pattern. So: **not expressible in version 1**, and
the two missing pieces are named.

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
    guard go = holds(may[f]) && examined_everywhere();
    insert(back_of(d, part::qualifiers), specifier<"noexcept">(), {.atomic = group_of(f, "noexcept"), .when = go});
    expect_changed(d, "noexcept: nothing it calls can throw", {.when = go});
  }
}
```

**Composes from:** `nodes_of`, guard-valued contributions (§8.3: the
greatest fixed point of an `all_of` system is exactly "may, unless
something on the way cannot"), a named group per function so every
declaration changes or none. One map, no round. **The gaps:**
`is_noexcept` (a function property; package Q5, with `is_virtual`,
`is_const` and their kind); a fifth fragment kind `specifier` and the
`qualifiers` list of a declarator as an editable list (package E7);
and one that matters for correctness: `nodes_of(syntax::call, d)` is
*written* calls. Implicit calls (destructors, conversions,
constructors of temporaries) throw too. The sketch is unsound until a
query gives the calls a function makes as resolved,
`callees_of(function)`; package Q5. The verifier would not catch this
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
the `if`) and gets the same hoisting checks without asking: they
belong to the landing (§4.4). `remove(other)` of an `else` branch
removes the optional part with its keyword (§4.5).

### 11.6 What the five say

| Transform | Verdict | Missing |
|---|---|---|
| 11.1 pattern to shared helper | composes | files and includes (G1) |
| 11.2 virtual to variant | **does not** | written types; template-id fragments (§17) |
| 11.3 `noexcept` fixed point | composes, unsound until | callees as resolved, function properties (Q5); specifier lists (E7) |
| 11.4 table-driven | composes | nothing |
| 11.5 lint and fix | composes | nothing |

Nothing needed a primitive named after the transform. The two real
holes are **types as written** and **what the compiler does that
nobody wrote** (implicit calls). Both are queries, not edit verbs:
the verb set held.

## 12. The extension path

**Without a host change**, a user or an L2 author can add:

- a named shape or a matcher: a function over `syntax_of`, `part_of`,
  `child_of` (`view.h` is sixty lines of these);
- an algorithm over the tree: `fold.h`'s `simplify` is one; a pattern
  matcher with captures is another (a `consteval` function returning a
  struct of `info`);
- a new composite edit: any combination of the five verbs under one
  group, with its own fallbacks on `refused`;
- a cross-unit protocol: facts, guard-valued contributions, named
  groups, a round;
- new code of any shape the four fragment kinds parse;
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
new declared change).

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
| `may_have_side_effects` | O(size of `e`) | memoised as above |
| `access_of` | O(1) | |
| `replace`, `remove`, `insert` on a node | O(1) plus the checks | the directive and separator checks are O(tokens of the element's separators) |
| hoisting checks | O(tokens of `S`) per landing | an index of identifier tokens per compound, built on the first landing in it: a compound with many unwraps is scanned once |
| `reorder` | O(k) for a list of `k` | |
| `spell` at a place | O(depth of the qualifier) per valuation, at most four | |
| `requalify(span)` | **one host call**, O(k × depth) for `k` references | the loop it replaces is `2k` to `4k` host calls: at 300 000 references and a microsecond per call that is a second per unit per pass, which is the whole budget of a unit |
| `contribute`, `holds`, guard operators | O(1) amortised | guards and keys are hash-consed |
| a fragment | O(text) once per distinct text (the parse at load), then O(holes) per use | |
| node digests for copies | O(size of the copied subtree), memoised bottom-up | nested copies share work: digesting a function after digesting its blocks costs the function's own nodes |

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
- the decision lists of `requalify`: at most four entries per
  reference; R5's "declared there" set is a hash lookup;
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
| the `reduce` entry | one evaluation; `keys_of` is O(keys), and a transform that walks every key in the evaluator pays for it |
| a round | one more map over every observer, less what memoisation saves |

### 13.3 Memoisation across observers (KS1, KS2, M5)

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
   `_named_groups`, `_rounds`, `_declared_shapes`, `_layout`. A
   transform states its needs with `#if` and `#error`, as today.
3. **What changes for an existing version 0 transform: nothing it can
   observe, with three things to know.**

   | Change | Why it is not a break |
   |---|---|
   | `calls_to(constructor)` returns constructions | `spec/api.md` §6.7 rule 2 says coverage grows; announced by `__slip_lib_meta_constructions` |
   | `spell` under a declared relocation gives a decision list | a version 0 transform cannot declare a relocation; without one, `spell` is unchanged |
   | reduce accepts a wrap with one replacement (§4.7) | it accepts more; nothing accepted before is rejected |
   | names reserved by `spec/api.md` §14 become functions | they were reserved for this |

   A version 0 transform that defined its own `slip::remove` was
   already ill-formed. One that defines `::reduce` gets
   `entry-reserved` today and an entry point after package F4: the
   only silent-looking change, and it is from an error to a meaning.
4. **Newly reserved**: `contains`, `callees_of`, `overrides_of`,
   `residual_of`, `min_of`, `max_of`, `tokens_of`, `types_of`.
5. **Provisional** (`spec/api.md` §8.4), each with its reason:

   | Names | Why |
   |---|---|
   | `expression<>`, `statement<>`, `declaration<>`, `type<>`, the hole syntax | may gain a token-sequence literal spelling (KS4) |
   | `access` and its values | use will show which distinctions matter; it is open either way |
   | `assumptions`, `assume`, `expect_assumed` | stage 2 of §9 may want the assumption named differently |
   | `reduce` entry, `round`, `request_round`, `prior`, `prior_keys`, `find`, `keys_of`, `folded` | the least exercised part; §8.6 is a first shape |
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
exact or silent. The requests remove the silences.

| Id | Request | Today | Size |
|---|---|---|---|
| KR10 | **Statement extents.** For every statement node, the token range it occupies as written: first token to last token, the terminating `;` included where the grammar has one; for `if`, the location of `else`; for a compound, both braces (exists). Under the same contract as the expression extents of `spec/ast.md` §21: exact or none, never approximate; a statement produced by a macro expansion reports expanded-token positions that Slip maps as it does for expressions. An opt-in side table like §21's, so a normal compile pays nothing. | A statement has `loc` (its keyword or first token) and child links. A compound has its braces. No end, no `;`, no `else`. | M |
| KR11 | **Clause extents.** Token ranges, under the same contract, for: each mem-initialiser (target name to closing bracket) and the `:` that introduces the list; each base-specifier (with `virtual`, access and attributes) and the `:` of the base clause; each written template argument of a template-id, with the `<` and `>`; each lambda capture including simple captures and the capture-default; each `catch` handler. The separators need no table: Slip finds the comma between two element extents. | Mem-initialisers have a target, a written index and one location. Init-captures have declaration extents; simple captures do not. Base-specifiers and template arguments have no ranges. | M |
| KS5 | **Evaluating a subject expression after the unit is finished: the contract.** A documented, supported way to call the constant evaluator (`eval_const` or its successor) on an expression node of a finished unit, any number of times, from the thread that owns the unit: what state must be retained, that evaluation does not change the AST or the tables Slip has read (no new instantiations visible in the written-reference table, or a statement of which appear), and that a failed evaluation leaves the state usable. With the result as a value Slip can read: boolean, integer with its type, string, and an opaque comparable token for the rest. | `Sema::eval_const`, `try_fold`, `fold_rvalue` are public and need a live `Sema`. Nothing says what a caller may rely on after the unit is done, or whether evaluation instantiates. | S (mostly specification), M if evaluation must be made non-mutating |
| KS6 | **Evaluation with overrides.** The same entry, given a map from expression nodes to constant values: when the evaluator reaches a mapped node it yields the value and does not evaluate the node. Needed for "what is this expression if these calls return `true`". Sub-expressions that the overrides make unevaluated (the right operand of `true \|\| f()`) must not be evaluated, as in ordinary evaluation. A node mapped to a value of the wrong type is an error of the call. | No hook. Slip's interim folds `!`, `&&`, `\|\|`, `?:`, `==`, `!=` structurally and calls `try_fold` on override-free subtrees. | M |
| KS7 | **Enumerating a template's specialisations in a finished unit**, with their template arguments as constant values (for a class-type argument, its member values). Slip uses it on the *transform's* unit to find every code fragment (a string as a template argument) and parse it before any subject is read. If the AST already lists them, a pointer to where is the whole answer. | Unknown to Slip; to be checked first. | S |
| KS8 | **A public side-effect query.** `has_side_effects(expression)` as a public, specified function: false only when evaluating the expression can write no object, call no function whose body is not visible and effect-free, throw nothing and read no volatile. With KS6's overrides as an optional argument (a mapped node has no effect and is not looked into). Slip's use is "may this operand be deleted", so the specification must say that `true` is always a permitted answer and `false` is a promise. | `has_side_effects` exists and is `pub(crate)`; its contract is the evaluator's internal need, not this one. | S to expose, M if the contract differs |

Order of need: KR10 and KR11 (every list edit and every statement
edit is exact-or-refused without them, and the interim derivation
refuses more than it should); KS5 (a contract, cheap, and everything
in §7 leans on it); KS6 and KS8 (form 3 beyond boolean shapes; stage 2
of §9); KS7.

Not requested for version 1, listed so the Kiln agent can plan (§17):
written types as nodes (type locations); lookup at a point; evaluation
entries with arguments; layout values with provenance in the digest
fields.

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
- **TB** marks the trusted base (digest, verify, `Declared`): extra
  review, and the full gate with the verification suite.
- Common STOP for every package: a check cannot be made exact (then
  it must refuse, and the refusal is the deliverable); a Kiln defect
  (report it, do not work round it); any need to change a payload that
  another section already has.

Sizes: S is under a day of an implementer, M one to three, L more, by
the measure of the packages so far.

### 16.1 The order

Six seats. A package starts when what it needs has merged.

| Wave | Packages |
|---|---|
| 1 | T1, V1, F1, F4, C2, E5 |
| 2 | T2, T3, Q1, V3, C1, F2 |
| 3 | E1, V2, C3, F3, F5, Q5 |
| 4 | E2, E4, R1, D1 (TB), G1, M1 |
| 5 | E3, E7, D2 (TB), D4 (TB), L2, E6 |
| 6 | D3 (TB), L1, P1 |

The acceptance test of this design is L1 and L2 passing with a
`raw-code` count of zero. The M4 milestone needs waves 1 to 4 and L2,
less G1, M1 and E4. The Kiln requests can land at any time: each has a
package that swaps the interim for it (noted where).

### 16.2 The packages

**T1. The written tree: parent map, `syntax`, `part`, expressions and
declarations** (M; needs nothing)
- Does: §3.1 for expressions, declarations and references;
  `syntax_of`, `operator_of`, `parent_node_of`, `part_of`, `child_of`,
  `children_of`, `nodes_of`, `enclosing_declaration_of`, `operator<=>`
  on `info`. Extends the existing walk of `kiln_subject/calls.rs` into
  the one parent map.
- Tests: `tree-identity` (rule 3 over every node of a unit),
  `tree-expression-parts`, `tree-declaration-parts`,
  `tree-reference-leaf`, `tree-implicit-absent`, `tree-template-pattern`,
  `tree-macro-null-extent`, `tree-nodes-of`, `tree-errors`.
- Mutations: a child reported under two parts; an implicit cast
  reported as a node; `nodes_of` in walk order instead of source
  order; `part_of` of a call's object reported as `operand`.
- STOP: a written node Kiln gives no extent for and that is not a
  macro case (a Kiln defect or a KE1 gap: report).
- Cost: the map is one walk, at most 16 bytes per node, built only
  when a tree query is made (a version 0 transform pays nothing:
  counter `tree-built` is 0 for the rename suite).

**T2. Statements as nodes** (M; needs T1; swaps to KR10 when it lands)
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

**T3. Clauses as nodes** (S; needs T1; swaps to KR11)
- Does: the clause sort; mem-initialisers (interim extents),
  base-specifiers, captures and template arguments as nodes with null
  extents until KR11, init-captures with extents.
- Tests: `clause-member-initializer`, `clause-target-reference`,
  `clause-base`, `clause-capture`, `clause-template-argument`,
  `clause-null-extent-is-not-editable`.
- Mutations: a mem-initialiser's extent taken from the constructor's
  declaration order instead of the written order; a delegating
  constructor's clause reported with a member target.
- STOP: none beyond the common ones.
- Cost: negligible.

**Q1. Constructions as calls; entity queries** (M; needs T1)
- Does: §3.2 and §3.3: `calls_to` over constructions, `is_class`,
  `is_constructor`, `is_data_member`, `members_of`, `template_of`,
  `type_entity_of`, `variables_of`, `references_into`,
  `references_within`, `how_found`, `is_dependency`.
- Tests: `construction-variable`, `construction-member-initializer`,
  `construction-temporary-and-cast`, `construction-new`,
  `construction-braced`, `construction-not-aggregate`,
  `calls-to-grows-feature-macro`, `variables-of-equals-filter`,
  `references-into-equals-filter`, `references-within-equals-filter`,
  `how-found-each`, `is-dependency-matches-verify`.
- Mutations: an aggregate initialisation reported as a construction;
  `variables_of` missing a reference-typed variable; `is_dependency`
  judged by spelling location where verify judges by expansion.
- STOP: `is_dependency` cannot be made the same function the trusted
  base calls (it must be one function, not two that agree).
- Cost: each index one pass over the reference table, built on first
  use; `how_found` O(1).

**V1. Values and `constant_value_of`** (M; needs nothing; KS5 states
the contract)
- Does: §7.1 and §7.2 rule 1; the subject's semantic state retained
  for evaluation.
- Tests: `value-bool-int-string`, `value-enum`, `value-not-constant`,
  `value-wide-integer`, `value-equality`, `value-of-template-dependent`,
  `value-memoised` (a counter), `value-errors`.
- Mutations: a non-constant reported as zero; an unsigned value read
  as signed; a string value that stops at an embedded NUL.
- STOP: evaluation changes what a later query answers (an
  instantiation appears in the reference table): stop, this is KS5's
  question.
- Cost: retained state must not raise the peak resident size of a
  subject unit by more than a few percent (counter in the harness);
  if it does, stop and report the number.

**V2. Assumptions, the fold under them, side effects (interim)** (M;
needs V1, T1; swaps to KS6 and KS8)
- Does: §7.2 rules 2 to 5 with the interim fold and the interim
  side-effect check, as one crate that D4 will also use.
- Tests: `assume-site`, `assume-fold-logical`, `assume-fold-conditional`,
  `assume-fold-comparison`, `assume-beyond-interim-is-null`,
  `assume-type-mismatch`, `side-effects-call`, `side-effects-assumed-node`,
  `side-effects-unevaluated-operand`, `side-effects-conservative`.
- Mutations: the right of `false && x` treated as evaluated; an
  assumed call still counted as a side effect; an arithmetic fold the
  interim does not prove returning a value.
- STOP: a shape where the interim would have to guess.
- Cost: linear in the expression; memoised per (node, assumptions).

**V3. `access_of`** (S; needs T1)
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

**C1. Code categories, `literal`, list copies, the raw counter** (M;
needs T1, V1)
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

**C2. Fragments: the header's compile-time checks** (S; needs nothing)
- Does: `fixed_text`, the four templates, the `consteval` lexer of
  §5.4's first row, as header code with tests that are *expected
  compile errors* of the transform.
- Tests: `fragment-compile-hole-count`, `fragment-compile-unbalanced`,
  `fragment-compile-free-identifier`, `fragment-compile-bad-kind`,
  `fragment-compile-list-fill`, `fragment-compile-ok`.
- Mutations: a keyword list missing a C++26 keyword (a free
  identifier slips through as a keyword, or the reverse); a string
  literal's contents lexed as identifiers.
- STOP: Kiln cannot evaluate the lexer at compile time within the
  transform budgets (report the fragment and the step count).
- Cost: compile-time steps linear in the text.

**C3. Fragments: the host** (M; needs C1, C2; KS7 if the pin lacks it)
- Does: the pattern parse at load, fills and their category checks,
  hole precedence, parentheses.
- Tests: `fragment-expression`, `fragment-statement`,
  `fragment-declaration`, `fragment-type`, `fragment-fill-category`,
  `fragment-repeated-hole`, `fragment-name-hole-declares`,
  `fragment-load-grammar-error`, `fragment-in-template-late-error`,
  `fragment-parentheses-needed`, `fragment-parentheses-not-added`,
  `fragment-raw-fill-counted`.
- Mutations: parentheses added round a primary expression; a
  grammar error reported at the first use instead of at load; a
  `spell` fill accepted in a `name` hole.
- STOP: the specialisations cannot be listed at the pin (send KS7;
  ship parse-at-first-use, which is the documented fallback).
- Cost: one parse per distinct text per job.

**E1. `replace` on a node; `refused`** (M; needs T1, C1)
- Does: §4.2, §4.3: the error model, the tier and directive checks,
  category, type, precedence; lowering to version 0's `replace`.
- Tests: `replace-node-expression`, `replace-node-statement`,
  `replace-node-tier1`, `replace-node-macro-body-refused`,
  `replace-node-crossing-refused`, `replace-node-directive-refused`,
  `replace-node-not-owned-refused`, `replace-node-category`,
  `replace-node-type`, `replace-node-parentheses`,
  `refused-has-no-effect`, `refused-caught-continues`.
- Mutations: a refused verb leaving an edit behind; the type check
  comparing before the lvalue-to-rvalue conversion; a directive inside
  a *copied* node treated as inside deleted bytes.
- STOP: a case where the type of a copy at its landing cannot be
  known in map.
- Cost: O(1) plus tokens of the node's boundary.

**E2. Lists: `remove`, `insert`, `reorder`, lowered in reduce** (L;
needs E1, T2, T3, F2)
- Does: §4.5 whole: list claims in the shard (its own section), the
  lowering, positions, optional parts.
- Tests: `list-remove-first-middle-last` for each of the eleven list
  kinds (one directory per kind), `list-remove-all-introducer`,
  `list-remove-two-neighbours-two-observers`,
  `list-remove-under-two-guards`, `list-remove-statement-lines`,
  `list-remove-comment-policy`, `list-remove-sole-body-refused`,
  `list-remove-declarator`, `list-insert-front-back-empty`,
  `list-reorder`, `list-reorder-and-remove`,
  `list-reorder-divergent`, `list-separator-from-macro-refused`,
  `list-directive-refused`, `list-optional-else`,
  `list-carried-edit-in-moved-element`; pipeline:
  `tests/transform/lists/shared-header-forty-observers`.
- Mutations: a trailing comma left when the last element goes; the
  `:` kept when every mem-initialiser goes; two removals in one list
  lowered to overlapping edits; a permutation applied before a
  removal's indices are fixed.
- STOP: a list kind whose separators cannot be located exactly at the
  pin (it stays refused until KR11; say which).
- Cost: lowering O(m log m) per touched list; reduce's memory per
  list, not per run. Test with a 10 000-element enumerator list.

**E3. Statements landing in a sequence: the hoisting checks** (M;
needs E2)
- Does: §4.4.
- Tests: `hoist-ok-last-statement`, `hoist-shadowing-later-use`,
  `hoist-shadowing-parameter`, `hoist-shadowing-macro-token`,
  `hoist-shadowing-dependent-name`, `hoist-lifetime-destructor`,
  `hoist-lifetime-extended-temporary`, `hoist-lifetime-trivial-ok`,
  `hoist-jump-switch`, `hoist-jump-label`, `hoist-using-directive`,
  `hoist-on-insert`, `hoist-in-fragment`, `hoist-single-statement-place`.
- Mutations: H1 looking only *after* the block; H2 ignoring a
  reference bound to a temporary; the checks run for `replace` and
  not for `insert`.
- STOP: destructor triviality is not available for some type at the
  pin (refuse there and report the type).
- Cost: one token index per compound, on first landing.

**E4. Wrap** (S; needs E1)
- Tests: `wrap-alone`, `wrap-with-inner-edit`, `wrap-with-replacement`,
  `wrap-with-copy-elsewhere`, `wrap-two-divergent`,
  `wrap-two-copies-is-not-a-wrap`.
- Mutations: the wrap carried along with a copy of the node; two
  wraps applied in arrival order.
- STOP: this changes `spec/edits.md` §5: an accepted set that version
  0 rejected. If any existing rejection test must change other than
  the one for rule 3a, stop.
- Cost: none.

**E5. Stances: `keep` and `refuse`** (S; needs nothing)
- Tests: `stance-keep-objects`, `stance-keep-and-same-edit`,
  `stance-refuse-is-a-finding`, `stance-refuse-fails-group`.
- Mutations: `keep` from one observer overridden by a `replace` from
  another; `refuse` reported and the group applied anyway.
- STOP: `spec/edits.md`'s stances mean something the two verbs cannot
  be mapped to exactly.
- Cost: none.

**E6. Re-indentation at apply** (M; needs E2)
- Tests: `indent-unwrap`, `indent-raw-string-untouched`,
  `indent-block-comment-untouched`, `indent-tabs-and-spaces`,
  `indent-macro-continuation`.
- Mutations: a shift applied inside a raw string literal.
- STOP: any case where the shift could change a token.
- Cost: linear in the moved bytes.

**E7. Specifier and qualifier lists; `specifier` fragments** (S;
needs E2, C3)
- Tests: `specifier-insert-noexcept`, `specifier-remove-virtual`,
  `specifier-insert-override-order`, `qualifier-insert-const`,
  `specifier-from-macro-refused`.
- Mutations: `noexcept` put after a trailing return type.
- STOP: the declarator's parts are not locatable at the pin.

**F1. Facts: declaration, boolean and set contributions, the fold**
(M; needs nothing)
- Does: §8.1 less guard-valued contributions and `sum`; a facts
  section in the shard; the streaming fold in reduce.
- Tests: `fact-all-of`, `fact-any-of`, `fact-key-set`,
  `fact-keyed-by-entity-across-units`, `fact-whole-run`,
  `fact-same-name-different-fold`, `fact-duplicate-contributions`,
  `fact-order-independent` (two shard orders, equal output).
- Mutations: a fold that counts a header's contribution once per
  includer where it matters (`key_set` size); the fact's name not in
  the key.
- STOP: none beyond the common ones.
- Cost: streaming; memory bounded by one key.

**F2. Guards** (M; needs F1)
- Does: §8.2, §8.4, §8.7's options: `guard`, `holds`, `contributed`,
  `examined_everywhere`, `.when` on edits and declarations, the OR
  rule.
- Tests: `guard-holds-needs-contribution`, `guard-not-holds-empty`,
  `guard-contributed`, `guard-false-is-absent`,
  `guard-same-edit-same-guard-collapses`, `guard-same-edit-or`,
  `guard-different-edits-divergent`, `guard-examined-everywhere-failed-unit`,
  `guard-on-declaration`, `guard-is-opaque` (a compile error);
  pipeline: `tests/transform/guards/member-across-units`.
- Mutations: `all_of` over nothing true; a false-guarded edit
  recorded as a `keep`; a failed observer not making
  `examined_everywhere` false.
- STOP: none beyond the common ones.
- Cost: one evaluation per distinct guard.

**F3. Guard-valued contributions: the solver** (M; needs F2)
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

**F4. Named groups** (M; needs nothing)
- Does: §8.5; a named-groups section; union across shards.
- Tests: `group-of-across-units`, `group-of-tag`,
  `group-of-fails-whole`, `group-require`,
  `group-false-guard-member-absent`.
- Mutations: the group's name including the observer; a rejected
  member in one shard not failing members in another.
- STOP: `spec/edits.md` §4.7's transitivity cannot be kept streaming.
- Cost: union-find over group names, external if large.

**F5. The `reduce` entry and rounds** (L; needs F2)
- Does: §8.6.
- Tests: `round-zero-prior-empty`, `round-request-from-map`,
  `round-request-from-reduce`, `round-only-last-effects`,
  `round-limit-not-converged`, `round-prior-keys-find`,
  `reduce-entry-reads-folded`, `reduce-entry-no-edits`,
  `round-deterministic-two-schedules`.
- Mutations: edits of round 0 surviving into the result; `prior`
  reading the current round; the limit applying the last round's
  edits.
- STOP: an entry named `reduce` conflicts with anything version 0's
  suite relies on beyond `entry-reserved`.
- Cost: a round is one map; the harness reports rounds and their
  wall time separately.

**Q5. Function properties, overrides, callees as resolved** (M;
needs T1)
- Does: `is_noexcept`, `is_virtual`, `is_const_member`,
  `overrides_of`, `callees_of(function)` including implicit calls.
- Tests: `function-properties`, `overrides-direct-and-transitive`,
  `callees-implicit-destructor`, `callees-implicit-conversion`,
  `callees-template-dependent`.
- Mutations: `callees_of` equal to written calls.
- STOP: implicit calls are not all recorded at the pin (list which;
  a request to Kiln is then drafted by the coordinator).

**R1. Spelling under relocation; `requalify`** (L; needs F2, Q1, E1;
touches what feeds `Declared`: **TB review** of that part)
- Does: §6 whole: `expect_relocated`, `expect_kept`, `namespace_in`,
  decision lists in the shard and their resolution, R1 to R9, the
  destination-names record, the bulk form.
- Tests: `requalify-r2-kept-no-edit`, `requalify-r3-qualifier-mapped`,
  `requalify-r3-leading-colons`, `requalify-r4-target-stays`,
  `requalify-r4-context-stays`, `requalify-r5-destination-declares`,
  `requalify-r5-declared-in-other-observer`, `requalify-r6-adl-together`,
  `requalify-r6-adl-split-function`, `requalify-r6-adl-split-operator-refused`,
  `requalify-r7-member`, `requalify-r8-tier1`, `requalify-r8-body-refused`,
  `requalify-r9-dependent-refused`, `requalify-dependency-file-skipped`,
  `requalify-bulk-equals-loop`, `requalify-guarded-variants`,
  `namespace-in-not-declared-here`; pipeline:
  `tests/transform/relocate/two-view`, `…/dependency-keeps-old-root`,
  `…/new-root-already-used`, each ending in `slip verify`.
- Mutations: R5 consulting this unit only; a variant chosen in map;
  a leading `::` added; an ADL call left unqualified when its
  associated namespace stays; a reference in a dependency file edited.
- STOP: any case where a rule would have to guess what lookup does
  (qualify or refuse instead, and list it); any disagreement between
  `expect_relocated` and the namespace rule of `spec/verify.md` §2.1.
- Cost: one host call for the bulk form; under a second per unit for
  300 000 references (counter `requalify-ns`); the destination-names
  record under 1 MB per shard.

**D1. Carried code** (L; **TB**; needs E1, C1)
- Does: §9.2: node digests, shaped exemptions derived from the edit
  set, the carried-code, replacement and literal obligations,
  `verified-as-declared`, the dropped-and-new list in the report.
- Tests (verification suite): `carried-copy-same`,
  `carried-copy-name-rebinds-fails`, `carried-copy-local-outside`,
  `carried-copy-type-changes-fails`, `carried-with-inner-edit`,
  `replacement-type-changes-fails`, `literal-wrong-value-fails`,
  `shaped-exemption-smallest-entity`, `dropped-code-listed`,
  `verdict-as-declared-not-verified`, `outside-exemption-still-compared`.
- Mutations: the obligation checked in one observer only; a name
  inside a carried node compared by spelling; a dropped extent
  missing from the report; the verdict reported as `verified`.
- STOP: any way for a transform's own output to decide what the
  verifier accepts beyond the edit set; any need to weaken an existing
  finding.
- Cost: digests memoised; verify's time on an unedited unit unchanged
  (counter).

**D2. Removed and created entities** (M; **TB**; needs D1, F2)
- Does: §9.4's first paragraph; `expect_removed`, `prospective`,
  `expect_created`; reduce writes only declarations whose guards held.
- Tests: `removed-entity-gone`, `removed-entity-still-referenced-fails`,
  `removed-under-false-guard-not-declared`, `created-entity-spelled`,
  `created-not-created-fails`.
- Mutations: a removed entity's surviving reference accepted.
- STOP: as D1.

**D3. Layout** (M; **TB**; needs D2)
- Does: §9.4: `expect_layout_changed`, `Declared.layout`, the masked
  hash, the cone report.
- Tests: `layout-cone-one-block`, `layout-and-other-difference-fails`,
  `layout-containing-class`, `layout-not-declared-fails`,
  `layout-report-states-limit`.
- Mutations: a non-layout difference hidden in the cone.
- STOP: KQ1's field list does not separate layout-dependent fields
  (then this needs Kiln; stop).

**D4. Declared assumptions and justified drops** (L; **TB**; needs
D1, V2; general with KS6)
- Does: §9.3.
- Tests: `assumed-site-listed`, `assumed-site-absent-fails`,
  `drop-justified`, `drop-claim-false-fails`,
  `drop-side-effect-fails`, `drop-without-claim-stays-declared`,
  `verdict-under-assumption`.
- Mutations: the claim taken from the transform's result instead of
  re-evaluated; a side effect in a dropped operand accepted.
- STOP: the fold crate of V2 cannot be reviewed as trusted code as it
  is (then the trusted base gets its own, and the two are compared by
  test).

**G1. Files and includes** (M; needs C3, F2)
- Does: `create_file`, `require_include`; equal creations collapse.
- Tests: `create-file-once-from-many`, `create-file-divergent`,
  `create-file-guarded`, `include-added-once`, `include-already-there`,
  `include-order-policy`.
- STOP: the include's place needs a policy the operator has not
  given (ask).

**M1. Tier 2: edits at the macro's definition** (L; needs E1;
research, may end in "not yet")
- Does: §4.6's staged row.
- Tests: `body-edit-all-expansions-agree`, `body-edit-one-disagrees-refused`,
  `body-edit-parameter-use-whole`, `body-edit-hash-operand-refused`,
  `body-edit-expansion-in-unowned-view-refused`.
- Mutations: an expansion in another observer not counted as a voter.
- STOP: any expansion whose agreement cannot be decided exactly.

**L1. `<slip/view.h>`, `<slip/fold.h>` and the flag removal, end to
end** (M; needs E3, V2, V3, F3, F4, F5, D2; D3 and D4 for the full
verdicts)
- Does: the headers of §10 as shipped L2; `remove_flag.cpp` as an
  example; the three forms as pipeline cases with `slip verify`.
- Tests: `tests/transform/flag/form1-static`, `…/form2-member-three-units`,
  `…/form2-blocked-by-escape`, `…/form2-failed-unit`,
  `…/form3-two-rounds`, `…/form3-written-blocks`,
  `…/form3-switch-object-stays-with-bool`, `…/unwrap-shadowing-keeps-braces`,
  `…/side-effect-refused`; `raw-zero-in-examples` covers the files.
- Mutations (of the L2 code, by the mutation harness): `simplify`
  emitting before the check pass completes; the dropped-region test
  removed (must give `buried`); `blocked` not contributed on refusal.
- STOP: any site where the example needs `text` or `cat`: that is a
  finding against this design; return it.

**L2. `<slip/refactor.h>`: `relocate_namespace` in L2** (M; needs R1,
E2, C3)
- Does: §10.1 as shipped L2.
- Tests: `tests/transform/relocate/l2-equals-native` on the M4
  fixture and, in the corpus run, on the M4 subset of LLVM (equal edit
  sets, equal verdicts); `…/forward-declaration-stays`,
  `…/specialisation-of-dependency-template`, `…/using-directive`.
- STOP: a difference from the native path that is not a defect of
  one of them (then the two specify different things; return it).
- Cost: map time per unit within twice the native path's.

**P1. Scale** (M; needs R1, E2, F3)
- Does: counters and budgets for the tree, the bulk forms, reduce's
  solver and the list lowering in the harness's performance track;
  the two-schedules determinism test on the corpus.
- STOP: any quadratic found: it is a defect of the package that owns
  it.

## 17. Beyond version 1

Named gaps, so that nobody finds them by surprise. None is needed by
§10.

| Gap | Shown by | Needs |
|---|---|---|
| **Types as written**: a type in a declaration as a node, with parts (pointee, template arguments, cv); `type_of` | 11.2; 10.3's function pointers; "`T *` to a smart pointer" of 07 §6 | Kiln: type locations for all written types (a request of KR3's size) |
| Template-id fragments: a template-name hole, an `arguments` hole of types | 11.2 | a hole kind; the pattern parse |
| Pack expansions as lists of one written element | 10.3 | a design: what `remove` of "the third argument" means for a pack |
| Lookup at a point ("what would this name find here") | R4 and R5 qualify more than needed | Kiln |
| Entries with arguments; evaluation per declaration, memoised | §13.3 | KS2 to grow |
| Layout values with provenance | §9.4 rule 4 | Kiln's digest fields |
| User-defined folds; `min`, `max` | none yet | reduce-side evaluation |
| A fresh-name generator with a hygiene guarantee | 11.1 if the helper's name could clash | a rule for uniqueness across units |
| Comments and blank lines as addressable trivia | list rule 5 is a fixed policy | a model of trivia |
| Directive-level edits other than includes (`#if` blocks, macro definitions) | [04](04-macros-and-configurations.md)'s research tracks | the preprocessing record as nodes |
| Guards over build configurations | [04](04-macros-and-configurations.md) | multiple configurations (M5) |
| Tier 3 (pasted, stringised) | §4.6 | research |

## 18. Open questions

For the operator:

1. **The verdicts.** §9 never reports a run that dropped code as
   `verified`: it is `verified-as-declared` (stage 1) or
   `verified-under-assumption` (stage 2), with the drops or the
   assumptions listed. Is that the statement wanted for a
   behaviour-changing transform?
2. **Layout.** Is one reviewed block per class (§9.4), with the limit
   stated in the report, acceptable for the first releases, with
   provenance later?
3. **A round is a second parse of everything** (§8.6). Form 3 needs
   one. On the motivating codebase that doubles map for such a
   transform. Acceptable, given that it is requested only when round 0
   finds a candidate?
4. **An operator found by ADL across the split is refused at the
   site** (R6) and not rewritten. The alternatives: write
   `ns::operator+(a, b)`, or add a using-declaration to the moved
   namespace. Which, if any, should the library offer?

For the coordinator:

5. **A specialisation of a dependency's template declared in owned
   code** (`template <> struct DenseMapInfo<Mine>` inside the old
   root). §10.1 keeps it in the old namespace. What do the namespace
   rule and WP-143/WP-144 say today, and must `expect_kept` cover it?
6. **Which path is M4's product**: the native `relocate_namespace`,
   with L2 as its equality test (this document's assumption), or L2
   itself once R1 lands?
7. **D11, the OR rule** for one edit under different guards from
   different observers: confirm against `spec/edits.md` §5's reading
   of an observer that does not claim.
8. **One fold crate in the host and in the trusted base** (V2, D4), or
   two compared by test?
9. **`inline namespace v0` stays** (§14 rule 1) although the brief
   speaks of version 1: confirm.
10. **M1** (edits at a macro's definition) is in the plan as research
    in wave 4. Keep it there, or after M4?
11. The interim fold and side-effect check ship before KS6 and KS8.
    They answer less, never wrongly. Confirm that "less" is acceptable
    for the first flag-removal runs.
