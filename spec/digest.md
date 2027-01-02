# digest — the semantic digest

Status: draft (M1). Implemented by `slip_digest` (the walk over Kiln's AST)
and `slip_model` (the `digests` section). The per-kind and per-field rules
are in `digest-kinds.md`; this file defines everything they
plug into. How two digests are compared is [verify.md](verify.md). Design rationale:
[03-equivalence.md](../docs/design/03-equivalence.md). The Kiln facts behind
this spec are in `research/kiln-ast-inventory.md` of the context repository.

The digest is what makes "everything resolves as before" checkable: a
summary of one translation unit's resolved program such that two parses have
equal summaries exactly when they are the same program up to the things
listed in §1. `slip_digest` and `slip_verify` are Slip's trusted base. They
are specified first, kept small, and tested by tests whose purpose is to
make them fail (§14).

## 1. Principles

1. **The standard for inclusion is code generation.** A fact is in the
   digest if code generation, constant evaluation or overload resolution of
   a later declaration can read it. Kiln generates code from the same AST,
   so the rule is applied field by field (`digest-kinds.md`): every stored
   field is classified, and the classification, not a judgement made while
   coding, decides.
2. **Spelling is not meaning.** Excluded: source locations; whether and how
   a name is qualified; the alias, using-declaration or injected name a type
   or entity was reached through; redundant parentheses (those around an
   operand that is not instantiation-dependent, outside a canonical
   operand: `digest-kinds.md` §7); `struct` against
   `class`; `override`; the names of parameters and of block-scope entities;
   comments, whitespace and macro structure. Where a written form *does*
   change what code generation reads, that effect is included as a fact of
   its own: a qualified call to a virtual function is non-virtual; an
   unqualified dependent call uses argument-dependent lookup at
   instantiation; `decltype((x))` is a different type. A field that keeps
   a written form and that instantiation, mangling or code generation
   reads is therefore in the digest, unless writing it would make one of
   the edits excluded above a difference; the effect of each such field is
   then written by the rows `digest-kinds.md` names beside it. What an
   operand inside a written type binds (`decltype(make(x))`, an
   expression template argument) is not spelling either, though the
   type or value that holds it is all the unit writes: it is written in
   the unit's operand unit (§2.4, WP-156).
3. **Nothing local to a parse.** No arena index, interning order, address or
   hash-map order reaches the digest. Entities are named by keys (§3) or by
   their position inside a unit (§4.3).
4. **End of translation unit only.** Kiln rewrites declarations in place
   until the unit ends (deduced types, resolved specifications, pending
   instantiations). The digest walk runs once, after the front end has
   finished the translation unit with no error diagnostics. Recovery can
   leave incomplete records even on valid-looking declarations (§9.5 of
   `digest-kinds.md`).
5. **Demand-driven state is kept apart.** What Kiln creates only when the
   translation unit uses it (implicit special members, implicit
   instantiations, lazily resolved specifications) is digested as *derived*
   units (§2.2), so that whether something was demanded never changes the
   digest of the thing it was demanded from.
6. **Unknown means different.** Anything the walk cannot digest exactly
   makes the unit *indeterminate* (§10), which compares unequal to
   everything, itself included. The walk has no default arm and no "other"
   case.
7. **Small on disk.** A shard carries one digest per file of declarations
   (§11), not one per entity, unless detail is asked for. Tens of thousands
   of observers that include the same headers cost tens of bytes each per
   header.
8. **Relative to the command.** The options of the compilation and the
   target (language mode, the sizes and signedness the target gives the
   builtin types, the contract semantic) are not digested. A digest is
   only ever compared with a digest of the same observer, which is the
   same command (`verify.md` §5). Two digests of different observers say
   nothing about each other ("Open questions").

## 2. Units

The digest of a translation unit is a set of **units**. A unit is one entity
with a key (§3) and the digest of everything that entity is, except the
content of other units, which it mentions by key. Comparing every unit
therefore compares the whole program: no unit needs to contain another.

### 2.1 Which entities are units

Every entity declared at namespace scope or class scope: namespaces,
classes and enumerations, enumerators, functions, variables, structured
bindings and the variable they decompose, data members, alias and typedef
names, templates of every kind, concepts, explicit and partial
specialisations, using-declarations and each name one brings into its
scope (a *using-shadow*), namespace aliases and deduction guides; and each
of the following, which declare no name: using-directives, using-enum
declarations, `static_assert` declarations, `consteval` blocks, friend
declarations, file-scope `asm`. A unit that declares no name is keyed by
its content (§3.3).

An explicit instantiation is not a unit of its own: it is a fact of the
specialisation it names, whose unit is then declared (§2.2) and says
whether it was explicitly instantiated, declared or defined. The members
of a class so instantiated, by an explicit instantiation declaration
(`extern template`) or definition, are declared units too, all of them,
whatever Kiln instantiated before (`digest-kinds.md` §5.2, §11.10). A
specialisation that was only named (a class template specialisation used
as an incomplete type) is not a unit either: nothing is known of it but
its key.

A specialisation whose substitution failed silently (Kiln's
`DeclArena::subst_failed`, kinds 1, 2, 3 and 5; §8, WP-136) is not an
entity of the program ([temp.deduct]/8: deduction fails; no
specialisation is formed). It is **no unit**, nothing lists it, and
nothing of its partly built declaration (nor of any parameter, local or
closure owned by it) is read. What a failed candidate decides is recorded
where it is decided and is already digested there: the callee an overload
resolution chose, the declaration the address of an overload set resolved
to, the partial specialisation an instantiation was made from, the value
of a requires-expression or a concept-id, the guide class template
argument deduction chose. A candidate that fails before and after changes
nothing; one that begins to succeed and wins changes the use's unit; one
that begins to succeed and loses changes no meaning. Leaving it out loses
no difference and removes a dependence of a translation unit's units on
which candidates were tried.

Entities declared inside a function body, a default argument, an
initialiser or a lambda are **local**: they are digested inside the unit
that contains them (§4.3) and are not units.

An entity declared more than once is one unit. Its digest covers the
entity as the declarations together define it (the definition; default
arguments from every declaration; attributes from every declaration), not
how many declarations there were or in what order. Attributes are the
exception: they are one list over the declarations, first to last, with
order and repetition kept (`digest-kinds.md` §10.1), because for some
kinds the first one written decides and for others each one counts.

One more unit exists per translation unit, the **order unit** (kind
`order`, parent `root`): the keys of the variables with static or thread
storage duration that are defined at namespace or class scope, in the order
of their definitions, and then the module units the translation unit
imports, in order. Initialisation order is program behaviour that no
other unit holds. An instantiated variable is not listed: its dynamic
initialisation is unordered ([basic.start.dynamic]), and where the front
end happens to emit it depends on where it was first used.

### 2.1a A friend that an instantiation defines

Instantiating a class specialisation declares its friends. A friend
function or function template that is defined there is defined from that
point of the translation unit on. If the entity is declared elsewhere too,
a program can name it without the class, and so tell whether the class has
been instantiated yet:

```cpp
struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
template <class T, class = decltype(flag(T{}))> /* ... */
```

What a later `flag(Tag{})` means, or whether it can be evaluated, depends
on which declarations came before it, and a candidate that overload
resolution drops can be the one that instantiates `Inj<int>`. Kiln's tables
say in which top-level declaration a class was completed, but not where inside
it, nor its order against the initialization of variables, nor whether a
compiler may instantiate it later. Images that agree there can still differ in
value, so the friend's presence refuses.

**Known limit.** The rule needs the friend in Kiln's record. A variable
template specialisation, or a static data member of a class template, that
is no constant and is only named (`template <int I> struct N { static
inline int m = Inj<I>{}.v; };` and a default member initializer `int h =
N<1>::m;` that nothing uses) is instantiated by g++ where it is named. Clang
and Kiln wait for its use (Kiln WP-5674), so the friend has no unit. An image
that moves the mention behind a reader of the friend then changes the value
with g++ and not with clang, and the records alone accept it by outcome. The
objects that g++ makes of the two texts differ, so a comparison of what the
database's g++ compiles tells them apart.

So each such friend has one more unit (kind `injected_friend`, in the `tu`
group). Its parent is the friend's own unit, so there is one unit for a
friend however many specialisations declare it. It is always
indeterminate, with the cause `effects/injected-friend`, its stream is
a single 0 and it has flag bit 4 (§11). The comparison refuses it in either
image (`verify.md` §4 step 1b).

A friend has the unit when all of these hold for one of its declarations:

- The declaration is made by an instantiated class specialisation or by a
  member class of one. **An explicit instantiation counts too**: Kiln
  records it in place of an implicit one that came before, and it says
  nothing of when the class was first instantiated.
- The declaration is **a definition**. That includes one that is deleted or
  defaulted, and one whose body Kiln has not instantiated because nothing
  needed it.
- The entity has **a declaration elsewhere**: any declaration outside that
  specialisation. One that another specialisation of the same class
  template makes counts.

A friend declared only in its own class is found through that class alone,
when the class is complete already. It has no such unit.

### 2.2 Declared and derived units

A unit is **declared** if the entity has a declaration written in source,
and **derived** otherwise. Derived units are:

- an implicitly declared special member function, an implicitly declared
  comparison operator or an implicitly generated deduction guide, **if it is
  referenced or defined** in the translation unit;
- a member of a local class defaulted on its first declaration, whether it
  is used or not (§4.3), except in a pattern;
- an implicit instantiation: a class, function or variable template
  specialisation whose kind is `ImplicitInstantiation`, a member of one
  (a member's kind is its effective kind, `digest-kinds.md` §11.10: the
  greater of its own and its class's, so a member of an explicit
  instantiation is declared whatever Kiln instantiated first), an
  instantiated default argument or default member initialiser;
- an entity every declaration of which an instantiation made outside its
  class (below), such as a friend declared only by a class template;
- a builtin function or type Kiln declares on first use;
- an entity that would be declared but **no declaration of which has a
  location** (Kiln's implicit global allocation and deallocation
  functions while no source redeclares them, `__int128_t`, an implicit
  `std::align_val_t`), whatever flags its declarations carry: a unit
  only if referenced, as a builtin (`spec/landed/model/WP-050.md`);
- the object of a class-type constant used as a template argument, keyed
  by its content;
- a **resolved property** of a unit, declared or derived (kind
  `resolved`, parent the unit it belongs to, its *owner*, name the
  property): a fact Kiln computes for a declaration only when something
  needs it. Present only if computed. It is a derived unit whatever its
  owner is (`digest-kinds.md` §11.1).
  The **definition** of an entity Kiln may define on use is one of these
  (the *definition class*, `digest-kinds.md` §11.9: an implicit
  instantiation, a specialisation named by an explicit instantiation
  declaration, every member of an instantiated class, an implicitly
  declared or first-declaration-defaulted function, a friend declared
  only by instantiations): such an entity is declared when it is named
  and defined only when it is used, so its unit holds the declaration
  and the resolved unit `definition` holds what the definition added
  (the body, the initialiser, a deduced type, the pattern a class was
  instantiated from, a class's members). Otherwise a use added in one
  function would change the digest of every instantiation it is the
  first to define, against rule 5 of §1. The entity's own unit is
  derived or declared as the entity is (the own unit of a member of an
  explicit instantiation is declared); its `definition` is derived in
  every case, so a difference in it is reported when both parses have
  it and differ (`verify.md` §4), and a `definition` on one side only is
  not a difference by itself.

A declaration is **instantiated outside its class** when its lexical
context is an implicitly instantiated class specialisation or a member of
one, and its semantic context is not: the friends an instantiation
declares, whose semantic context is the namespace. Such a declaration is
no part of a declared unit: everything a declared unit reads over the
redeclaration chain (the declarations merged, the definition, the
pattern an entity was instantiated from) leaves it out, so a use that
instantiates a class does not change the units of the entities it
befriends (rule 5 of §1). An entity all of whose declarations are
instantiated outside their class is a derived unit; it is keyed as a
friend is (§3: a member-like friend in the class specialisation that
declares it, any other in its namespace). Its unit is read from one
declaration, its **canonical candidate**: the declaration whose declaring
class specialisation (its lexical context) has the least mapped key,
compared by the key's bytes (§3.4); among declarations one specialisation
makes (a friend declared twice), the one whose own declaration stream has
the least digest. The unit's stream, its origin file and its name are read
from the canonical candidate, once, so the unit does not depend on which
specialisation came first, and a definition another candidate holds is
no part of it (that definition is its class specialisation's).

When Kiln identifies a pattern friend with a separate redeclaration
chain (WP-5134), the pattern friend shares its unit with that chain if
the chain contains a written declaration. A chain made entirely by
instantiation adds a derived unit and retains the pattern friend's
declared unit (WP-434).

A declaration in the body of a templated function, or of an instantiation
of one, that names an entity outside that function (a block-scope
`extern` declaration of a function or variable, a friend of a local
class) is no declaration a unit reads, and an entity declared only by
such declarations is no unit. Kiln chains the pattern's declaration to no
other ([temp.spec.general]/2), and an instantiation's declaration repeats
the pattern's: the entity it names is the one its pattern's declaration
names. Instantiating the function makes or moves no unit.

What an instantiation adds to an
entity that also has written declarations (a friend's definition) is the
class specialisation's: its friend unit refers to the entity, and the
definition is the entity's resolved unit `definition`.

**Every instantiation has a unit** (WP-158). Every function body and
every default argument or default member initialiser that Kiln
instantiated in this parse is in the stream of a derived unit, whatever
made the front end instantiate it: a call, an unevaluated operand
(`decltype`, `sizeof`, `noexcept`, a requires-expression), a conversion
(a closure to a function pointer), a deduced return type, an address
taken. Its key, group and cause are those above: the body is the
`definition` of its specialisation, or written in place in the unit of
the local type's owner; the default is a `default_argument` unit
(§4.3). The rule is checked against what Kiln instantiated, not against
the units the walk chose: the counter `digest.instantiated.unheld`
(§12) counts

- the bodies of the functions in Kiln's list of instantiated function
  definitions (`DeclArena::fn_def_insts`), and of every function
  declaration with a body that an instantiation made (its own
  specialisation or member-specialisation kind, else the kind of the
  context it is declared in: a local class's member, a lambda's call
  operator in an instantiated body);
- the default arguments of the parameters of those function
  declarations, and the default member initialisers of fields an
  instantiation made;
- the initialiser of every variable an instantiation made that is not
  local to a function: a variable template specialisation, a static
  data member of a class template specialisation (also a member of a
  local class in an instantiated body). A variable declared in a
  function body is not one: its initialiser is a statement of that
  body and is held with it;

that no kept unit's own stream wrote, leaving out a declaration in a dependent
context (a pattern, written as one) and one inside a local type that a
stream met and could not number (§4.3 "What these rules do not yet
show": the unit that holds it is indeterminate, unequal to everything).
It is 0 over every fixture (§13 item 7) and is reported on the corpus.
Where it is not 0, `<order>` is indeterminate for
`digest/instantiation-unheld` (WP-156 fix round 5, the coordinator's
note), and so is its operand unit: a route by which an instantiation has
no unit fails closed in production too, not only in the tests that read
the counter.

"Wrote" is exact: a body, a default or an initialiser counts as held
only when it is written where the unit's own stream is being written
(the unit's level, not in a profile, not detached, not a numbering
walk: the condition under which the emitted mark is recorded in place,
§11). A walk whose stream is dropped holds nothing: the second walk of
a default argument's immediate invocations, and the streams of the
candidates the canonical candidate of a friend is chosen from (§2.2
above). The counter reads what Kiln instantiated, so it cannot see a
definition Kiln never made: see the limit of §2.3 "a friend definition
not instantiated".

**Every body is in at least one unit** (WP-611). Every body the front end holds
belongs to at least one compared unit. The exceptions are named below: one
class is counted apart, and the others count as in no unit. A *body* is what it holds for a declaration
beside the declaration itself: a function's body, a constructor's
initialisers, a parameter's default argument, a default member initialiser, a
variable's initialiser, an enumerator's value, a lambda's capture
initialiser; written, defaulted, implicit or instantiated, used or not. "The
front end holds" and not "the program has": a defaulted or implicit body exists
only when something uses it, so an unused one is in no arena and in no unit. Each is written by a kept unit's own stream:

- the unit of its entity, or that unit's `definition` or `default_argument`,
  where the entity has one (this section);
- the unit of the local type around it, where only an operand declares the
  type (a lambda in a written type or a template argument, §4.3 "A local
  type in an operand");
- else the nearest unit around it: a member of a local type is written in
  place in the unit that holds the type (§4.3).

A member of a local class that is defaulted on its first declaration is of
the definition class: Kiln makes its body on use, so the stream that holds
the class cannot write that body without depending on the use (§1 rule 5).
It is therefore a derived unit of its own, keyed under the class, as an
implicit member is, and its `definition` holds the body with the functions
the body selects. Before WP-611 it was no unit and the body was in no
stream.

An operand unit (`<operands>`) is no holder. It says what a lookup found. The
gate that publishes a change rejects a row of it as any other (`migrate.md`
§8), but it holds no body that nobody wrote where it stands: a member that the
front end supplies in a lambda, whose selection no text names, is in no operand
unit. A body that only such a unit wrote counts as unheld.

A body that one image alone has gives no row of its own unless its unit is
marked. The wrong image is refused by the row of what uses the body. The
reason is an argument, not a proof: the front end makes such a body because
something names it, so if one image alone has it, a user names it in that
image alone; that user changed, is itself marked, or is indeterminate, and
then the gate decides. Tests hold it in both directions, through a standard
library template, a virtual call, an implicit conversion in a caller whose
text does not change and a constant expression.

The rule is checked from the front end's side. `digest.bodies.unheld` (§12)
goes over every declaration of Kiln's arena, not over the units or over
what the walk visited, and counts each body that no kept stream wrote
("Wrote is exact" above). The fixtures where it is not 0 are named with their numbers
(§13), and each is a shape this section or §10 names. Where it is not 0,
`<order>` is indeterminate for `digest/body-unheld`, so `slip verify` does not
call such a reader verified. The cause alone does not stop `migrate run`: like
any other `indeterminate` finding whose recorded part is the same in both
images, it is published and named as not verified (`migrate.md` §8). In the
programs we have, other rows stop each such image, with one exception: where two
namespaces declare a function with C linkage with different default arguments, a move
that changes the value of the second one has no row but `<order>`, and the ordinary
mode of `migrate run` publishes it. With site ladders and with the judged engine
nothing is published. The exception is pinned (`derived_rows/c_linkage_defaults.txt`),
and that other rows stop the rest is no proof for other programs. A rule of the
gate for `unaccounted` causes is a later unit. A count of 0 says
that every body is compared, not that the front end selected in it what the
compilers select: a selection that is wrong in both images is no difference.

At least one, and not exactly one: "exactly one" does not hold for four shapes,
whose bodies are written more than once.

- Everything with a body in an expansion statement (`template for`) of a function
  template, or of a member or a generic lambda, that is instantiated: the
  statement's own variable, the variables, lambdas and members of local
  classes in it, as the template's pattern has them. In no template, an expansion
  statement inside another one: the inner statement's own variable.
- A lambda in a constraint of a class template's member function (before its declarator
  or after it), or of a hidden friend's template head, when the class is instantiated.
- A lambda in a default member initialiser or a default argument of a local class: its
  body, its captures and what is declared in it.
- The variables of a structured binding of a tuple-like object at namespace scope, one
  for each name.

Such a body is compared at every place that writes it, so a difference in it is unequal
at least once and none is hidden. A limit: `slip migrate run` charges a difference to the
edit at its place, else to its unit if that unit moves, so it can hold a unit more when the
second copy is in another moving unit and nothing is edited at the difference; no program
with that was found. `digest.bodies.twice` counts the bodies written more often than there are
declarations that hold them (Kiln gives an instantiation its pattern's
expression where nothing in it depends on the arguments, so one expression
can be the body of several declarations). It is no cause of anything: it is
pinned for every fixture and for programs of each shape, so a new one shows as a number
that moves (§13).

In no unit, and counted in `unheld`:

- A lambda or a local type in a signature whose substitution failed. The front end
  keeps what it built for the attempt, and the attempt is no entity. The body never
  runs, but the type it returns can decide that the attempt fails, and with it which
  candidate is called. A change of that kind is a row on the candidate, on its operand
  unit or on the satisfaction of its constraint, whose recorded part differs, and
  often on the caller.
- What stands past the walk's depth limit (§12.1). The unit around it is
  indeterminate too, for `walk/depth`.
- Three variables of an expansion statement that no statement declares, a range that a
  `std::meta` function iterates, and the default argument of a function with C linkage
  that two namespaces declare with different ones.
- What a statement expression declares in the operand of a `decltype` or `typeof`, or
  in an array bound: an initialised variable, or a class with a body in it. A macro
  such as `MAX` with `__typeof__(a) _a = (a);` puts one there when it is used in its own
  argument, `MAX(MAX(a, b), c)`, and so do `decltype(MAX(a, b))` and
  `static_cast<decltype(MAX(a, b))>(c)`. Such an initialiser is never evaluated, and only
  the operand's type is used, but Kiln records that for a name's use
  (`NonOdrUse::Unevaluated`) and not for a variable. Slip does not conclude it from the
  shape of the tree, so the reader is not verified, right or wrong. With a record that
  says it of the variable, its initialiser could be counted apart, as the bodies of
  the next paragraph are.

One class of bodies has no unit and is counted apart: what is inside a local type without a number
(§4.3, "Numbering an owner"). It is not in `unheld`, whose 0 says nothing about
it; `digest.bodies.unnumbered` counts it. There are two kinds of place:

- The closure of a lambda in a concept or a constraint, a template's signature
  or default template argument, an alias or variable template, a type written in
  a template, a base, an enumerator or an alignment. A unit that names such a
  type is indeterminate, so every unit that uses it is unequal to everything.
  This is a limit and not a rare shape: code in C++20 and later writes lambdas
  in these places.
- The closure of a lambda in a constant array bound
  (`char a[([] { return 7; }())];`, of a variable, a member, an alias, a
  parameter or a type in an expression) or in the argument of an attribute that
  is a constant (`vector_size`, `assume_aligned`, the priority of `constructor`).
  Kiln holds the body, but the array type and the attribute keep the value
  alone, so no stream reaches the lambda. The value
  is compared (§2.3 "an operand that only a type or a value holds"), and the
  body runs during translation only, so a change in it that leaves the value
  alone changes nothing the program does; what it instantiated has its own
  units. The unit that has the array or the attribute is **not** indeterminate, and
  an image is accepted without this body compared. A local class in the lambda with
  an implicit or defaulted member is the exception: the member has a unit under the
  closure, which has no number, so the reader is not verified.

Three things the front end keeps where a body stands are not written:

- An implicit deduction guide's default argument is a placeholder without a
  source expression: overload resolution reads that it is there and never its
  value, and a call evaluates the constructor's own default argument, which has
  its own `default_argument` unit. It is no body and is not counted.
- A defaulted comparison needed in an unevaluated operand only: Kiln builds its
  body to read the exception specification from it and drops the body, and the
  variables it declared stay in the arena. The specification has its own unit. A
  defaulted function has no variable in source, so its variables count as a part
  of its body and never alone.
- The constructor call Kiln adds to an instantiated variable whose pattern has no
  initialiser (`template<class T> A<T> v;`, a static data member of a class
  template) is decided by the variable's type and the units of its class, and
  `definition` does not write it (`digest-kinds.md` §11.9). That unit is its
  holder all the same. A change of the constructor it selects is a row on the
  class: on the deduction of the constructors, on a constructor's constraint, on
  a default argument or on a default member initialiser.

An implicit member that Kiln has declared but nothing references is not a
unit: whether Kiln declared it depends on which lookups happened. What such
a member would be is determined by its class, whose unit holds the facts
(`DefinitionBits`: triviality, deletedness, constexpr-ness of each special
member).

### 2.3 Demand-driven state

Kiln's account of what in the AST exists only because the translation unit
used it (Kiln `62afe3289`), and where each goes. At the pinned
`49015a109` (WP-218; `76435783a` before its merge round 2, `fba458ceb` from PR #61, `fd3b10ed0` from WP-191,
`040bc36bf` from WP-173, `60fb5ab9d` from WP-163,
`4a83f6e3c` from WP-066) it still holds: what Kiln added since (the
definition-context operator sets, the names of an overloaded member access,
the shadows of a using-declaration, the owner of a closure, the checked mark
of an attribute, `ColdDeclData::written_decl_type` for deduced placeholders,
`ColdDeclData::decl_qualifier`, `TemplateTables::explicit_inst_qualifiers`,
`CallExpr` `ExprFlags::MEMBER_SYNTAX`, `DeclArena::decl_gen`) is recorded
where the source is parsed, whatever the unit uses, and the written-reference,
declaration-extent and static-initialization-fact tables exist only when a
client turns them on, as does the preprocessing record, which is the
preprocessor's and not the AST's.
Every digested parse turns the written-reference table on (WP-156 fix
round 3; §2.4 site 9): it is what the source wrote, the same whatever
the unit uses.

| State | In the digest as |
|---|---|
| Implicit special members: declared by lookups, defined on odr-use | derived unit if referenced or defined; else nothing |
| Implicit instantiations of every kind; the specialisation tables and their order | derived units; order not digested |
| Bodies of a closure's conversion functions; definitions of defaulted comparisons; the implicit `==` of a defaulted `<=>` | `resolved` unit `definition` of their derived units |
| The definition of an implicit instantiation or implicit member: body, initialiser, deduced type, the pattern chosen for a class | `resolved` unit `definition` (§2.2) |
| An instantiated default argument or default member initialiser; whether one is still pending | derived unit; the pending mark is not digested |
| The value of an immediate invocation inside a default argument, computed at its first use | `resolved` unit |
| A function's deferred exception specification, once resolved | `resolved` unit; which functions can be deferred is a rule of `digest-kinds.md` §11.2 |
| A deduced return type of a template member | `resolved` unit `definition` of the instantiation |
| A variable's evaluated constant value (`eval`), default-argument immediate values. At Kiln `4a83f6e3c` `eval` is written when Kiln checks the declaration's initialiser: with the declaration, or, for one made by instantiation, when a use instantiates it (`digest-kinds.md` §11.3) | `resolved` unit |
| A class's key function; `dtor_delete`, `dtor_delete_this` (set when a virtual destructor is defined, which for an implicit or defaulted one is on use), `inheriting_ctor`, `inherited_ctor` (set when Kiln declares the inheriting constructor, on use) cold maps | `resolved` unit of the class or function |
| The operators that the loops over a range argument of a metafunction selected (`eval_loops`), kept when Kiln made a body to evaluate the call | `resolved` unit of the specialisation |
| The values of the temporaries a variable's initialiser extends | with the variable's value, in its `resolved` unit |
| "vtable used" marks | not in the AST: nothing to digest |
| "A complete definition was required" marks; the lists of classes completed and of function definitions instantiated; the tables that record which specialisations exist and in what order they were made | not digested |
| Record layouts (`Ast::layouts`) | not digested (§6, last rule) |
| Concept satisfaction and normal-form caches | not digested; the result stored in each expression is (§6) |
| `USED` and `REFERENCED` marks; linkage and visibility caches | not digested |
| Lazily declared builtins (`builtin_id`, `lib_builtin`) | derived unit if referenced |
| `source_loc` values | symbolic (§9) |
| Arena indices and interning order of declarations, types, constants | never digested (§1 rule 3) |

`digest-kinds.md` marks each field behind a row of this table `demand`.
A field that turns out to be demand-driven and is not in this table is a
defect of this spec: the "demand independence" test (§14) exists to find
them.

Derived units are compared when both parses have them. A derived unit that
only one parse has is not by itself a difference (`verify.md` says when it
is reported): the reference that demanded it is in some unit, and that
unit's digest differs, except where the demand is recorded in no unit (a
substitution whose result is not kept, a candidate no longer considered).
Such a demand can start or stop an instantiation that runs or is emitted
without being called: a dynamic initialiser, a destructor that is not
trivial, a function with the attribute `used`, `constructor` or `destructor`,
a definition another declaration can refer to. No unit both images have need
differ for it. So a one-sided derived unit marked emitted unreferenced (§11)
is a finding of its own (`verify.md` §4 step 3, WP-155).

**A limit: names bound in a substitution whose expression is not kept**
(WP-153; found by WP-139, `spec/landed/edits/WP-139.md` finding 3). A
substitution whose expression is not kept is seen by its outcome, never
by what its names bound:

```cpp
struct Base { static int s(); };
namespace n { struct S : Base { static int s(); }; }
template <class T, int = sizeof(T::s())> int call() { return 0; }
int u() { return call<n::S>(); }
```

Rename `n::S::s`. `T::s` at `call<n::S>` now finds `Base::s`. Every
digest is equal: the default argument's value is in the
specialisation's key, and the substituted expression is nowhere. The
shapes, and the outcome that is compared today:

| Shape | Outcome that is compared |
|---|---|
| a default template argument at a use that takes it | the argument, in the specialisation's key |
| an alias template's pattern at `A<X>` | the type the alias names |
| a requires-clause, a type-constraint or a concept-id at a satisfaction check | the stored result; the candidate chosen |
| a partial specialisation matched (`void_t<decltype(swap(…))>`), also one that matched and was not chosen | closed by the substitution unit of each committed match (§2.5, WP-267) |
| a signature substituted during deduction (`-> decltype(T::s())`, a parameter type), also of a candidate that lost | the specialisation's type |
| a `noexcept` or `explicit` operand substituted at instantiation | the stored value |
| the type of a non-type template parameter, substituted with the arguments before it | the converted argument |
| a requires-expression, or an operand that only a type or a value holds (`int a[sizeof(T::s())]`), in an instantiated declaration | the value; the type |

In each of these an operator, a constructor or a conversion function
that the substitution selected is as unseen as a name is.

No call evaluated at run time is written in such an expression: it is
an unevaluated operand, or it is evaluated during translation. So no
call of the substituted expression changes at run time while the
outcome is equal. Two things are not proven.

The first is the statement Slip makes, "every name resolves as it
did": in a namespace migration, the argument-dependent lookup inside a
trait can find another `swap` and the trait still say yes.

The second is behaviour that follows from what was instantiated. A
name that binds a function with a deduced return type instantiates its
body. That can instantiate a definition that is emitted whether or not
it is referenced: a variable of static or thread storage duration whose
initialiser or destructor runs, a function with the attribute
`constructor`, `destructor` or `used`, or a definition that a declaration
both images have refers to (§11, "The mark", rules 6 and 7). Such a demand
is written in no unit but the operand or the substitution's own, so the
argument of the paragraph above does not hold for it: the
derived units it made are on one side only and no unit both sides have
differs. Since WP-155 such a definition's unit carries the mark
emitted unreferenced (§11), and `spec/verify.md` §4 step 3 reports the
one-sided marked unit as `derived_only_pre` or `derived_only_post`. It
holds whether the substitution succeeded or failed after the name
bound.

The same behaviour changes with no name bound to another entity, when
a candidate is no longer considered:

```cpp
extern "C" int puts(const char *);
inline int note() { puts("registered"); return 0; }
template <class T> struct Tr { static int r; };
template <class T> int Tr<T>::r = note();
namespace lib {
struct X {};
template <class T> auto probe() { return (void)&Tr<T>::r, 1; }
template <class T, int = sizeof(probe<T>())> void f(T, char);
}
void f(lib::X, long) {}
void use() { f(lib::X(), 0); }
int main() { use(); }
```

Write the call `::f(lib::X(), 0)`: the callee is the same function,
argument-dependent lookup no longer supplies `lib::f`, its default
template argument is not substituted, `Tr<lib::X>::r` is not
instantiated, and the program no longer prints. No record of what
names bound can see this. WP-155 closes it: a derived unit that is
marked emitted unreferenced, and that one image only has, is a finding
(here `derived_only_pre Tr<lib::X>::r::<definition>`; pitfall row E24).
`spec/landed/digest/WP-153.md` §1 has the programs and what closes
each; `spec/landed/verify/WP-155.md` has the mark and the rule.

**What the operand units close (WP-156).** A name in an operand that
only a type or a value holds, inside a written type (`decltype`,
`typeof`, an expression template argument, a `noexcept` operand, the
written argument list of an alias template specialisation), is written
in the operand unit of the unit that holds the type (§2.4): outside any
template (`decltype(n::S::s()) v;`, which §1 rule 2 alone would make
spelling) and in a declaration an instantiation made (a specialisation's
substituted return type, parameter types and `noexcept`, a member of an
instantiated class). Of the shapes above, these are closed where such
an operand is written: the substituted signature of a specialisation
that exists, a `noexcept` operand substituted at instantiation (in the
operand unit of the resolved `exception_spec` unit), and an operand in
a written type of an instantiated declaration. What stays a limit, by
name, each pinned by an equal pair whose comment names it
(`tests/equal/_/limit-operands-*`):

| Limit | Why | Asked of Kiln |
|---|---|---|
| a type name alone in an array bound (`int buf[sizeof(X)]`), not substituted by a specialisation | Kiln keeps a constant bound as a value only, for every declarator; the site (3) is reserved. A name in a bound's expression (`sizeof(make(x))`) is a site-9 entry and is written (§2.4, WP-156 fix round 3; a dependent one, in a specialisation, by its own row: fix round 4), and so is a dependent type name a specialisation substituted (its own row, written whatever its slot: fix round 6, `tests/differ/_/operands-array-bound-type-name-in-specialisation`), so the limit narrows to a type name alone that no specialisation substituted | the bound as written (KR9 §5.11) |
| `explicit(e)` of a function template specialisation | the stored value only; the pattern's own stream walks the written operand | |
| a template candidate that lost to a non-template | no declaration in the parse: Kiln did not instantiate it (the compatibility level of `docs/wp/WP-155.md`) | whether it deduces there |

An adjusted parameter of an instantiated function (`decltype(T::s())
q[2]` is `int *`), named a limit by `docs/wp/WP-153.md` (B7.2), is
closed at the pin: `ParamData::original_ty` keeps the type before
adjustment after substitution too, and the walk reads it
(`tests/differ/_/operands-adjusted-parameter`). So is the written type
of a compound literal of array type (`compound_literal_written`,
`digest-kinds.md`; `tests/differ/_/operands-expr-holders`).

An operand that writes no reference (`noexcept(true)`, `array<char, 4>`)
is not written; neither is a deduced type. An instantiation-dependent
operand is not written as one (its instantiation's is the
specialisation's, `digest-kinds.md` §4.4), but the holders inside it
whose own operands are not instantiation-dependent are, each an entry
(`W2<sizeof(make(x))>` in `decltype(t, W2<sizeof(make(x))>())` of a
pattern's signature or local, or in the expression argument
`W2<sizeof(T) + sizeof(Wr<decltype(make(x))>)>`; WP-156 fix round 2,
X4 to X6). A lambda or statement expression inside such an operand
fails closed (`operands/dependent-body`): its body is not walked for
holders.

Nothing is counted for this limit. The AST holds no fact that says a
satisfaction check or an alias template-id was substituted, and what
it does hold (that a specialisation took a default argument or was
made from a partial specialisation) is true of every specialisation of
a standard container (`spec/landed/digest/WP-153.md` §12). The design
that removes the limit is `spec/landed/digest/WP-153.md`; what it needs
of Kiln is `docs/requests/KR9-substitution-bindings.md`.

**The first stage is in (WP-267).** A partial specialisation's match is
no longer seen by its outcome only: each match Kiln commits has a
substitution unit, the walk of what the match built (§2.5). The other
shapes of the table stay this limit until their stage lands; Kiln at
the pin commits keys of no other kind, and a key of a kind the walk does
not read fails closed (§2.5). One limit is the table's own and stays
(WP-153 S9): **a key's root is that of the first run.** Kiln
substitutes a key once and answers every later use from its cache, so
the unit holds what the first match bound. A compiler that matched
again at a later use, after a declaration was added to an associated
namespace, could bind the second use otherwise; the unit cannot see
that. It is the compatibility level of `docs/wp/WP-155.md`: a program
whose matches of one partial with the same arguments bind differently
at two points is ill-formed, no diagnostic required.

**A former limit (closed at Kiln `fd3b10ed0` by WP-3686, WP-191): a friend
definition not instantiated** (found by the review of WP-158, its finding F1).
Before Kiln WP-3686, a friend function defined in a class template and declared
again by another declaration that an instantiation also makes was not
instantiated when the redeclaration instantiated *later* was the one the call
named:

```cpp
struct D;
template <class T> struct B { friend int fr(X u, D*) { return static_cast<T&>(u).mf(1L); } };
template <class T> struct A { friend int fr(X u, D*); };
struct D : B<X>, A<X> {};
int w() { return fr(X(), (D*)nullptr); }
```

Rename `X::mf(long)`: the call in the body keeps the old name and now
binds `X::mf(int)`. No digest differs, the counter
`digest.instantiated.unheld` is 0 (Kiln made no body to count), and the
verdict is `verified`; clang 19 runs the pre-image with status 0 and
the edited tree with status 1. The orders:

| Order | Outcome |
|---|---|
| two classes, the definition's (`B`) instantiated first, the redeclaration's (`A`) second | **wrong `verified`**: no definition, the pair is equal |
| one class, the definition first, the redeclaration after it | Kiln makes no definition either; the digest fails closed: the two friend declarations collide (`digest.collisions 1`), the friend's unit is indeterminate on both sides |
| two classes, the redeclaration's class first (`D : A<X>, B<X>`) | works: the definition is instantiated, `fr(X, D *)::<definition>` differs |
| one class, the redeclaration first | fails closed, as the other one-class order |

The cause, as far as read at Kiln `4a83f6e3c`:
`instantiate_function_definition` (`kiln_sema/src/templ/class.rs:1626`)
starts from `member_redecl_instance` (`:2318`), which returns the
declaration itself whenever it was instantiated from a pattern; the
search for the redeclaration whose pattern has a body (`:2329`) is
reached only for a declaration that was not, so the later friend's
pattern, which has no body, is the one instantiated, and nothing is.
Kiln WP-3686 (PR #948 `60449e5d9`, pinned in WP-191) fixed this: in both
two-class orders `fr(X, D *)::<definition>` is instantiated and differs
(`rules/wp158/friend-two-classes-rev`, pitfall R26 `bad/`). The original
request to Kiln is recorded in `docs/wp/WP-158.md` ("Fix round 1", "For
Kiln"). The rules pairs `rules/wp158/friend-two-classes-rev` (now
differing) and `friend-twice-one-class-rev` (failing closed via the
collision) and the pitfall row R26 pin this behaviour.

### 2.4 Operand units

The digest writes a type by its canonical form and a constant by its
value (§4.2, §7). A name inside an expression that only such a type or
value holds is then written nowhere:

```cpp
namespace lib { struct X {}; int make(X); }   // a migration leaves make behind
template <class T> int make(T);
lib::X x;
decltype(make(x)) y;                           // lib::make, or ::make<lib::X>: `int` both times
template <class T, unsigned long N> struct array {};
array<char, sizeof(make(x))> a;
```

Every unit that has such an expression has an **operand unit**
(WP-156; the design is `spec/landed/digest/WP-153.md` §3.7 as ruled in
its §13.2): key kind `operands`, parent the unit's key (`Parent::Unit`),
name `operands`, no discriminator. It is a derived unit, in the derived
group of its parent's file (none for a parent in the translation unit's
group), whatever its parent is: a declared or derived entity, a
specialisation, a content-keyed unit, a resolved unit (`definition`,
`exception_spec`), a `default_argument` unit. An operand unit has no
operand unit. Its cause is its parent's (§10), and its own.

For a content-keyed parent, the operand digest participates in the
parent's discriminator (§3.3, WP-475). The operand stream is available
before the key is formed. The operand key still follows from the parent
key alone, so the verifier can find the part in either image without
walking its contents.

**Where the operands are read: the holders of a written type.** A
declaration's written type (the return type, each parameter's type
before adjustment, a variable's and a variable template
specialisation's, a field's, a typedef's and an alias's type, an
enumeration's fixed underlying type, a base specifier, a friend's
type); a using-declaration's qualifier; a template head's non-type
parameter types and default type arguments (a template template
parameter's head included); the argument list as written of an
explicit or partial specialisation and of a class's explicit
instantiation; in an expression, the template arguments and the
qualifier of a reference to a declaration, of a member expression, of
a concept-id and of an unresolved or dependent name, and the written
type of a cast, `sizeof`, `alignof`, `typeid`, a type trait, `new`, a
compound literal, `__builtin_offsetof`, `__builtin_va_arg`,
`__builtin_convertvector`, a generic selection, a pseudo-destructor's
destroyed type, a requires-expression's parameters and type
requirements; inside a written type, a nested-name-specifier's types,
and a dependent name's qualifier and arguments. One traversal
destructures every variant of a written type with every field bound
(`operands::slots`, Layer S: each field is a slot that is read, a
denotation, a folded value or plain), and the matches over
declarations and expressions (`operands.rs` `signature`, `holders`)
list every kind by name, so a kind or a field Kiln adds fails to
compile until it is placed; a census (`operands::census::SLOTS`)
gives every stored written type of Kiln's role tables a row. Inside a written type the
**operands** are, by site:

| Site | Operand |
|---|---|
| 1 | `decltype(e)` |
| 2 | `typeof(e)` (`__typeof__`) |
| 3 | an array bound, a vector size, an address space or a pack index in a substitution unit's root (§2.5): the expression as built. Elsewhere reserved (a value only at the pin; the limit of §2.3) |
| 4 | an expression template argument |
| 5 | reserved: a pack index (absent after substitution at the pin; its names are site-9 entries, §2.4) |
| 6 | `noexcept(e)` of a function type |
| 7 | reserved: `explicit(e)`, which the unit's own stream walks |
| 8 | the written argument list of an alias template specialisation |
| 9 | a written name no stream walked (below): the reference to its entity |
| 0 | what Kiln does not keep, indeterminate for its cause |

The walk of a written type reads only what is written: it stops at what
a name denotes (a typedef's or alias's underlying type, a class), at a
substituted parameter's replacement (type or non-type), and never reads
the type of an expression or a type a placeholder deduced (a variable
declared with `auto` or `decltype(auto)`, and a function with a deduced
return type, have no written type but the placeholder's
type-constraint, `Same<decltype(make(x))> auto`: its initialiser or
body is in its own stream; the type-constraint is read where Kiln keeps
it, a template parameter's or an undeduced placeholder's; where it
does not, or keeps it apart from the deduced type (a placeholder
variable's `written_decl_type`, a `new`'s `cast_written` since Kiln
WP-3784, WP-218), its names are site-9 entries and trigger T4's, below). An instantiation-dependent alias
specialisation's list is not written, but an operand in it that is not
instantiation-dependent is, as is one in a dependent name's qualifier
or arguments: no pattern's spelling holds it. A holder met inside an operand gives
its operands as entries of their own, right after the entry that holds
them (`decltype(sizeof(decltype(make(x))))` is two entries). Where a
function has parameter declarations, its parameters' operands are read
from them and not again from its type.

**What is written.** An operand of sites 1, 2, 4 and 6 is written only if
its walk writes a reference to a declared entity or a selection (a
callee, a constructor, a conversion, an operator function, a local
object), or is indeterminate: `noexcept(true)`, `array<char, 4>` and
`decltype(0)` add nothing. A site-8 list is always written: the name
that moved shows only in its canonical arguments (`void_t<typename
T::t>`). An instantiation-dependent operand is not written: a pattern's
own spellings hold it (`digest-kinds.md` §4.4). A unit with no written
operand has no operand unit.

**The stream.** Per declaration of the entity, in declaration order (the
operand unit of a part, and of a unit of no entity's declarations, has
one group): if the declaration has written operands, their `count` and
then each; a declaration with none writes nothing. The declaration the
parent's stream is read from also holds, after its signature's
operands, those the parent's stream met in what it writes in place (its
body, its initialiser, its locals, the members of a local class, a
lambda's parameters), in the walk's order. An entry is `uv` its site,
then the ordinary walk of the expression (§6), or for site 8 the
canonical form of each argument. After the entries, the operand unit's
own-spelling list (`digest-kinds.md` §4.4 "Spellings"). So a transform
that adds or removes a declaration with a written operand changes the
operand unit.

**The parent's state.** An operand is written in its parent's state:
the parent's parameters, locals and local types have the numbers the
parent's numbering gives them (§4.3: the owner's numbering walks its
operand entries after its own stream and before its parts), `this` is
the parent's. A parameter of a function type that no function
declaration holds (`void (*fp)(int a) noexcept(noexcept(f(a)))`) is
written by its depth and index (`Ref::param`). The names digest (§9) of
the entity is fed by the written entries only.

**Site 9: the written names no stream walked** (WP-156 fix round 3,
the ledger; `spec/landed/digest/WP-156.md` §2.7). Every digested parse
records Kiln's written-reference table (Kiln `spec/ast.md` §18): an
entry for each name written in the source, in a macro or not, with
its entity, its role and the declaration that holds it. An entry takes
part when it has an entity, is neither dependent nor unresolved, and
its entity is no namespace or namespace alias. Its unit is the unit
that holds its holder (for a declarator group's shared entry, each
declaration's). For a function-prototype parameter, use Kiln's recorded
text owner (Kiln §18.3.2, WP-4702). For a class specialisation, start the
member-map lookup from that same declaration. The original holder and
written-reference order are preserved. An unowned prototype parameter,
such as one of an explicit function or variable template instantiation,
keeps its existing unit. An entry held by the translation unit or a
declaration no unit holds belongs to `<order>`. Namespace parts that
share a mapped key still collide (§3.4).

**A written destructor type** (WP-325, Kiln §18.4) has a `Type`
entry at the tilde, separate from the selected destructor's `Member`
or `Expr` entry. Its resolved type name is the operand unit's at site
9, including scalar pseudo-destructor names and the resolved rows of
a dependent destructor's specialisations. The type name can bind to
an alias even when the selected destructor is unchanged.

**A friend-form row** (WP-238, FD-1, design 232r §2.3 & §6.4). A resolved
friend-form row (`FriendTarget::Decl`, not `DEPENDENT`) has already selected
its target entity: it reads its written `qualifier` and template `args` into
the unit's own-spelling list (and does not write `found` — any arrival that
changes the winner changes the target, while a losing candidate has no effect),
and for `FriendFormKind::Class` writes its own heads in key form. An unresolved
or per-specialisation friend-form row is written by what it names: its kind,
`EVERY_SPEC`, `DEPENDENT`, its `entity` and sorted `found` set by referent, its
template `args` as written, its own heads, its trailing requires-clause, and
its qualifier — dropping a pure-namespace or `::` qualifier (leaving only type,
dependent-identifier, or splice components) **for `FriendFormKind::Specialization`
rows only** (which always carry a non-empty `found` set, so `friend int g<>(C);`
and `friend int ::n::g<>(C);` are equal exactly when they find the same
templates and name the same one). For every other `FriendFormKind` (such as
dependent `Function` and function-template rows), clang binds each
specialisation by qualified lookup in the named namespace, so the canonical
qualifier is the referent and is written. `operands::friend_form` scans the
qualifier's type components only for `Specialization` rows and scans the
qualifier for all other non-`Class` rows. **Known over-refusal (two-view
unresolved `Specialization` loser, WP-238 re-check b SF2):** an unresolved
`Specialization` row inside a class template compares its `found` set by
referent, so a two-view migration where a staying old-root dependency retains
a losing candidate (e.g. a `requires false` overload) still rejects the
template even though the candidate never wins
(`verify_wrong_images::wp238_fr1_two_view_dep_loser_tmpl_overrefuse`; resolved
non-template friends do not write `found` and verify,
`wp238_fr1_two_view_dep_loser_right`).

**A friend class template's own head** (WP-126 fix round 3, WP-211). An entry
written in the template-head of a friend that names a class template of
no class is the friend's unit's, on both spellings of the friend. An
unqualified friend (`FriendFormAnswer::None`) redeclares its target, and
the redeclaration holds the entries of its head (Kiln `spec/ast.md`
§18.3), so each entry that redeclaration holds is the friend's, and
`operands::begin` skips that redeclaration on the target's own unit while
`operands::friend_form` scans the head of an uninstantiated unqualified
friend class template on the friend's unit (never scanning defaults, since a
friend template's outer parameter list cannot carry default template arguments
— nested template-template parameter defaults are legal in C++ and are omitted
from the friend's key-form head too — and member targets' defaults belong to
their own declaration). Kiln WP-5134 records the unqualified friend in a
class template's pattern as a redeclaration when it names an existing
namespace declaration. When the friend comes first, `Ast::entity_key`
links it to the later namespace declaration and `Ast::pattern_friend_declared`
provides the chain used for linkage and other properties (WP-434).
A qualified one (a resolved `Class` row of
`Ast::friend_form` with a head of its own) leaves them to the befriending
class, so an entry that class holds is the friend's when Kiln records it in
that friend's own template-heads (`Ast::friend_head_refs`, Kiln WP-3782;
`operands::ledger::FriendHeads`). Until WP-218 Slip matched the entry's
preprocessed translation-unit position against each friend's span, a
second reading of the source that the record replaces (ledger row 33). The friend's key-form head
(`own_spelling::write_friend_heads_key`) meets the names its expressions
write in its own stream, concept-ids included, not those of a key or a
type's digest it computes (`type_nesting == 0`): a non-dependent name in a
dependent written type of the head (`decltype(U{}, K)*`) stays a site-9
entry of the friend's operand unit on both sides. An instantiated friend
of a class template whose `FriendFormAnswer` is `None` normalises its head
to the target's representative (`Walk::representative`) so unqualified and
qualified spellings agree in the specialisation (while dependent member
types in an instantiated friend head still wait on Kiln K1).

**A specialisation's own rows** (WP-156 fix round 4, the fourth
review's WRONG-ANSWER 1). A dependent entry of a pattern takes no part
itself; what it binds to in each specialisation is Kiln's
per-specialisation row (Kiln §18.9: the pattern entry, the key and the
entity), and each such row that has an entity, is not unresolved and
names no namespace is an entry of the key's unit, with its pattern
entry's role and location. A row that names nothing (the specialisation
selected a built-in operator, Kiln's `SPEC_BUILTIN`, or the name is
unresolved there) is an entry too (WP-156 fix round 5, the coordinator's
ruling 1b): met by any expression a kept stream of its unit wrote at its
location that is not instantiation-dependent, otherwise written as `uv
9`, `uv 0` (the reference's `none`) and `uv 1` for built-in or `uv 2`
for unresolved, after the unit's entity entries of the same pattern
entry, built-in first, each once. So a built-in or unresolved use on one
side against a function on the other is a difference of the operand
unit. For a class specialisation the row's holder
is the member instantiated from the pattern entry's holder (or from its
nearest context that is a member: Kiln's member map), and its unit that
member's; with none, the class's. A row its unit's stream did not meet
and no part takes is deferred to the resolved unit `definition` when
the unit has one (the instantiated body or initialiser,
`digest-kinds.md` §11.9), which decides it as a part does. Within one
pattern entry's rows of a unit, the entries are written in their
entities' mapped key order, each entity once (the rows are recorded in
instantiation order). So a dependent name in a place no stream of the
specialisation walks (a bound folded to a value, a `vector_size`, a
pack index, a `noexcept` operand, a default argument, a requirement
of a satisfied constraint, an alias template's or a default template
argument's substitution) is a site-9 entry of the unit that holds it:
an alias template, a default template argument and a constraint are
keyed by the template, concept or declaration itself, so their rows
are entries of its unit (`tests/differ/_/operands-spec-*`; pitfall
N53). A row keyed by a specialisation of a deduction guide Kiln
synthesized (an implicit `CXXDeductionGuide`: Kiln WP-3794 records the
names its explicit-specifier met for the deduced arguments) belongs to
no unit, since that guide is an on-demand unit nothing names: it is
`<order>`'s, claimed and written at site 9 like any row no unit holds,
so a rebinding there is a difference of `<order>`'s operand unit (WP-218;
`differ/_/k6-tu-*`). The same holds for a row keyed by such a guide's
function template: Kiln keys the names the guide's own constraint met by
the template (its §18.9.2), and the template's pattern is the guide
(WP-774; `head_coverage.rs` `wp774_*`). A guide written in the source is
a unit of its own and keeps its rows.

- **Met**: the entry's name expression (role `Expr`, `Member`,
  `Operator`, `UdSuffix`, `Concept`, and `Template` for a class
  template named for argument deduction in an expression) was written
  by a kept stream of its unit (its own, or an operand entry that is
  written): a `DeclRefExpr` or `MemberExpr` at the entry's name
  location with its entity, an operator call's callee, a `new` or
  `delete` expression's operator function at its qualified name, a
  `ConceptSpecializationExpr` at the concept's name with its concept,
  a functional cast, temporary object or unresolved construction whose
  written type deduces the entity's template, at the name's qualified
  start (WP-156 fix round 4, ruling 2: a concept-id or a deduced
  template name alone in a bound, `char a[C<X> ? 1 : 2]`,
  `int b[sizeof(Wr{1})]`). Nothing more is written. An expanded fold
  expression's operator call is at the `...`, not at the operator its
  pattern entry is at: such a specialisation's row is not met and is
  written (a second record of what the body's stream holds).
- **Deferred**: its name, with its entity, is under a root a part of
  the unit walks (the `noexcept` operand of `exception_spec`, a
  `default_argument` unit's expression), or it is a specialisation's
  own row and the unit has a `definition` part (above); the part
  decides it at its own end, met by its stream or written in its
  operand unit.
- **Unmet**: written in the unit's operand unit, after its groups, as
  one more group in table order: `uv 9`, then the reference to the
  entity, in the unit's state (for a row that names nothing, the
  reference's `none` and its kind, above). No role, spelling or
  location is written.

A name that joins no expression (a type or template name, a concept
name in a declaration's constraint that no expression holds) cannot be
met; it is written, with every entry of its range, where
the unit has one of these **triggers** (each read from the AST, with
no location):

| | Trigger | Entries written |
|---|---|---|
| T1 | the unit is a namespace's or `<order>`, or a prototype parameter's text owner holds an entry recorded with a namespace or translation-unit parameter context | every such entry |
| T1b | a class one of whose members its own explicit instantiation names | every entry the class itself holds |
| T2 | a declaration whose qualified declarator-id (`Redecl` entry) has a qualifier component that is not a namespace, a class that is no specialisation or an enumeration (a template-id, an alias or typedef, a `decltype`) | the declaration's entries through the last of its qualifier's |
| T3 | the unit read a value Kiln folded (a `_BitInt` width, a vector's count, an address space) | every entry |
| T4 | a declaration whose type a placeholder deduced, or a unit with a `new`, that holds a concept name | the declaration's entries through its last concept name (for `new`, every entry) |
| T5 | a friend function template specialisation | every entry it holds or a prototype parameter it owns holds, and every entry of the befriending class's unit (a parameter written in the friend's declarator is a `ParmVar` linked to no function, KT1 2.9 (f); since Kiln WP-4018 the friend owns its own prototype parameters, and only *qualified* friends adopt nested prototype parameters, Kiln `spec/ast.md` §18.3 — in an unqualified friend specialisation a nested prototype parameter stays with the class, as on error recovery; `operands-friend-spec-param-nested` proves it) |

In a trigger's range a name of the unit is written by its entity, so
a transform that changes which names are written there (a typedef
replaced by its type) changes the operand unit; a rename or a
relocation does not. T2, T4 and T5's ranges are a holder's, read once
over the whole table. A prototype parameter keeps T5 in its text owner's
operand unit if the owner is a friend specialisation or the recorded
parameter context is a befriending class.
A specialisation's own row that no join takes is
written whatever its slot (WP-156 fix round 6, the coordinator's
ruling 1): which stream would meet a name a specialisation substituted
is not known, so none is claimed silently (a dependent name in a
lambda's constrained parameter, or in the requires-clause of a function
or class template, is in no trigger's range). It is counted under the trigger whose range
of one of its pattern entry's holders holds the pattern entry (fix
round 5, the coordinator's ruling 2), else as `unjoined`.

Kiln WP-3743 (pin `fba458ceb`), WP-3794, and WP-3919 / WP-3920 (pin
`ad39b2f43`, PR #1049) record per-specialisation `SpecRef` rows for
dependent names in template-heads (including member templates at any depth,
alias templates, and default template arguments), deduction-guide and
constructor `explicit(expr)` specifiers, and deduced placeholder
type-constraints (`C<typename T::X> auto v`, deduced return types, variable
templates, dependent template names `T::template Z<int>`). WP-231 retires
the old unrowed-entry heuristics (WP-156's placeholder-constraint and
template-head guards, whose causes the `retired-causes` lint keeps out of
this spec) and reads Kiln's records directly
(design 231r, `docs/design/notes/231r-head-coverage.md`).

**Coverage of substituted head entities.** The entities a template head
resolves to after substitution are operands through Kiln's
written-reference records, frame by frame:

1. *Instantiation* (including the nested frames that default-argument
   checking and template-template argument matching open, and, since Kiln
   WP-4189, the deducibility check of class template argument deduction
   through an alias template: its defaults, requires-clause and
   right-hand side): one `specs()` row per substituted written name.
   Each row is an operand of the unit that owns its key, or of `<order>`
   when no unit claims it.
2. *A substitution Kiln could not record* is reported as a `SpecMiss`.
   Every miss is consumed: by the unit its key maps to, as
   `kiln/spec-row-miss`, or else by `<order>` with the same cause. No
   miss is filtered. Kiln's frame of the miss (`SpecMiss::frame`, Kiln
   WP-4788) decides only the cause's class (WP-350): a debtor every one of
   whose misses Kiln frames as a discarded or failed substitution with no
   key made (`discarded-no-key`) owes `unaccounted kiln/spec-row-miss`,
   Kiln's declared incompleteness; one miss of any other frame (a real
   instantiation, the fail-closed `unknown`, a key-less frame, a repeat of
   a committed key) makes it `unsupported kiln/spec-row-miss`. The
   classification names every frame Kiln has, with no default, so a frame
   Kiln adds later is classified before it builds
   (`crates/slip_digest/src/operands.rs`, `discarded`). Either class
   leaves the unit indeterminate; only `verify.md` §4 step 5 tells them
   apart.
3. *A failed substitution* has no row. It contributes only its outcome,
   which is an operand of the unit that observed it (the chosen
   overload, partial specialisation or specialisation).
4. *A redeclared head* contributes the rows of its first declaration;
   redeclarations are bound to it by the redeclaration operand.
5. *A partial-specialisation match* contributes a substitution unit
   (§2.5). Its keyed rows include bindings in the substituted non-type
   parameter types since Kiln WP-4210.

Zero rows for an entry therefore means "no instantiation frame
substituted it", not "nothing substituted it" (an unused alias template
such as libstdc++'s `std::aligned_storage_t` contributes nothing). The
cases not covered are named limits:

- `spec-row-unkeyed`: Kiln marks a legacy `specs()` row reached outside a
  key scope at least once. A positive mark for Alias, DefaultArg,
  Satisfaction or NttpType refuses the observer through `substitution/unkeyed`
  (§2.5). The legacy table still compares a set over the template's
  substitutions. The substitution units compare the same bindings per
  concrete key, including plain and delegated uses (Kiln WP-4479/4480,
  WP-4481 and WP-4483). A non-type template parameter's type can
  produce a marked row with no committed key. Kiln also uses NttpType
  for its template-template parameter region. The table's set cannot
  prove which instantiation selected each binding.
- `partial-match-args-unrowed`: a dependent name in a partial's written
  argument list for which Kiln notes a miss instead of a keyed row. A
  qualified template name in a dependent qualifier now has the three
  rows supplied by Kiln WP-4470. The wrong binding changes the match and
  its binding-preserving control verifies (`qtn_rows_since_kiln_wp4470`).
  Kiln WP-4456 supplies the macro-written rows. The tests named
  `…_rows_since_kiln_wp4456` reject the wrong bindings through those rows
  and verify the relocation controls.

**Trust boundary.** These records prove that every substitution Kiln
performed is compared. They do not prove that Kiln performed every
substitution the language requires; that is Kiln's conformance, held by
differential tests against a reference compiler on each head position
(the "Nope twin": the probed member replaced by an undeclared one must
be rejected by both; `slip_kiln --test nope_twins`).

**Conservation.** Every entry that takes part is decided by its
unit's end (or its part's). After the walk, an entry no unit decided
(its unit was never written, or it is a specialisation's own row
deferred to a `definition` unit that was never written: the unit has a
definition, so the name is in no unit) is counted
(`digest.operands.names.unclaimed`) and makes `<order>`'s operand unit
indeterminate (`operands/unclaimed-name`); an entry deferred to another
part never written is counted apart (`digest.operands.names.undemanded`)
and is no cause. `unclaimed` is 0 on both sides of every fixture of
the digest's tests (§13 item 9).

**Named limits that fail closed:** `kiln/written-refs-not-recorded`
(the table is off or not whole: `<order>`'s operand unit);
`kiln/spec-row-miss` (above);
`operands/unclaimed-name`; `kiln/friend-form-not-carried` (a friend
read from a module image); `kiln/bit-int-width` (a pattern's
`_BitInt(e)`, whose width Kiln keeps as a profile);
`kiln/fold-arrow-star-no-oper-set`
(a pattern's fold over `->*` with no `operator->*` set, §8.1);
`operands/splice`;
`operands/dependent-body`; `operands/limit`; `operands/unwalked-local`
(a site-9 entry naming a local the unit's numbering never met, which
is not self-contained). A local no numbering met is declared in an
expression no stream walks; it is **self-contained**, and its entry is
neither written nor refused (counted in
`digest.operands.names.self_contained`; WP-156 fix round 4, ruling 3),
when it is declared in a lambda-expression
(the innermost closure among it and its contexts) and the entry's
holder is that closure or inside it, is inside the closure's owner
(`Ast::closure_owner`, when that is no namespace), or is a context of
the closure that is no namespace (a specialisation's own row is held by
its specialisation or member; the instantiated closure of a default
argument or a member's bound is inside it). A name of a closure's
entity is inside the lambda-expression, is its call (`[]{ ... }()`),
or reaches it through an object of a type the closure declares, whose
write is indeterminate wherever no numbering met it. The names inside
such an expression that bind outside it are entries as any other. What
stays refused is a local of an unwalked expression that is no lambda
(a GNU statement expression, which its
unit's spelling refuses first: `tests/indeterminate/_/operands-unwalked-local-statement-expression`),
and a lambda's local named from a holder none of these is. A
parameter, a requires-expression's among them, is no such local: an
operand writes it by its depth and index (S6;
`tests/equal/_/operands-requires-param-bound`).

**Named limits that stay `equal`**, each with a pinned pair
(`tests/equal/_/limit-operands-*`): a type name alone in an operand
Kiln does not keep, in a slot no trigger names (the class is closed
by Kiln, KT1 2.8); a type name alone in an array bound that no
specialisation substituted (§2.3; a name in a bound's expression is
unmet and written, a dependent one by its specialisation's own row; a
type name in a pack index is no longer a limit since WP-156 fix round
6: a dependent one is its specialisation's own row, written whatever
its slot, `tests/differ/_/operands-pack-index-type-name`, and another is
the pattern's, `operands-pack-index-type-name-not-dependent`); a member
template name after `.template` in an expression no stream walks. A
concept-id or a deduced class template name alone in a bound is no
such limit: both are joined (WP-156 fix round 4, ruling 2;
`tests/differ/_/operands-concept-*`, `operands-ctad-bound`).

**The template-keyed swap** (WP-156 fix round 5, the fifth review's
note), a named limit that stays `equal` with no pinned pair: the rows of
an alias template, a concept and a default template argument are keyed
by the template, concept or declaration itself (Kiln keeps no
specialisation for them), so its unit writes them as one set per
pattern entry, each entity once. Two specialisations that exchange what
a name binds (`D<X>` binding `f` and `D<Y>` binding `g` on one side,
the other way round on the other) write the same set: the exchange is
invisible to the template's unit. Each specialisation that has a unit
of its own (a class's `D<X>`) still writes what its own streams hold.
Closing it needs Kiln to key such a row by the specialisation's
arguments (a KT1 item when a transform needs it).

The constraint of a guide Kiln synthesized has the same limit in `<order>`
(WP-774). When three classes deduce through one guide and the constraint finds
one of two functions that are no templates, a class can change from one to the
other while the set in `<order>` stays `equal`. **`<order>` does not refuse that
image; two other units do**: the user of the deduction, whose type changes, and
the guide's satisfaction unit (§2.5), which has one key per class and is
indeterminate today (`substitution/no-account`: Kiln has no region for a guide).
A change that lets `substitution/no-account` pass must keep comparing the two
sides of that unit, or the image could be accepted
(`wp774_one_guide_for_three_classes_is_refused_beside_order`).

**`noexcept` of a specialisation** (a function whose exception
specification can be deferred, `digest-kinds.md` §11.2): its operand
belongs to the operand unit of its resolved unit `exception_spec` only,
never to the specialisation's own, so a use that resolves the
specification changes no unit both images have.

**A member template of a class made by instantiation.** Its partly
substituted signature is in its own key, so a name that moved in it
would give a unit on each side only. The class's lists write the keys
of its member templates that are derived units, sorted
(`digest-kinds.md` §5.5 `members-other`): for a class whose definition
is its resolved unit `definition` (§2.2), that unit.

**Comparing.** An operand unit is compared as any derived unit: on both
sides, unequal is a `derived_changed` finding of the operand unit (the
report shows each side's operands). Its unit's flags have bit 2 set
(§11). On one side only, with a parent both images have, it is a
finding too, `derived_changed` of the operand unit (`spec/verify.md` §4
step 3, WP-156 fix round 5): every binding of a name in an operand to
an entity that is not built in is written, so a change of binding always
leaves a unit on at least one side. On one side only with its parent on
the same side only, it goes with its parent. Replacing an operand with
its value, and removing a redeclaration that wrote one, are therefore
refused (`verify.md` §4 step 3's named limit).

The counters are in §12; the key in `digest-kinds.md` §3.1 and §3.2;
the sites as a class in `digest-kinds.md` §11.11.

### 2.5 Substitution units

The first table stage of `spec/landed/digest/WP-153.md` (§10 stage a,
as revised by design 267r; WP-267). Slip parses with Kiln's substitution keys
on (`-fkiln-written-ref-keys`, Kiln `spec/ast.md` §18.14) whenever it
asks for the written-reference table; a key adds no `specs()` row
(Kiln §18.14.8), so nothing else the digest reads changes.

**The unit.** One derived unit per committed key, including keys with no
rows. Its kind is `substitution`, its parent is the unit of Kiln's
`SubstKey::template` (`D`), and its name is `substitution(k)` for Kiln's
kind number: 1 PartialMatch, 2 Satisfaction, 3 DefaultArg, 4 Alias,
5 Deduction, 6 NttpType, 7 BaseClause, 8 VarInit, 9 ConstexprBody.
The discriminator writes the key's canonical arguments as a
specialisation's (`digest-kinds.md` §3.3). A DefaultArg or NttpType
discriminator first writes the zero-based parameter position from Kiln's
parameter record: the defaulted parameter, or the non-type parameter
whose written type was substituted (Kiln §18.14.1). Its arguments are
the prior arguments. A Deduction discriminator
first writes `SubstKey::deduction()`'s encoded step, explicit count and
parameter index. Its arguments are those known at that step. The unit's
file is `D`'s. It
inherits `D`'s key cause and the discriminator's cause, and goes with
its owner when keys collide (`units::mark_part_collisions`). A report
names the partial match, satisfaction check, default argument, alias,
deduction, non-type parameter type, base-clause, initializer or
constant-evaluated body with its arguments, and numbers default parameters from one.

**The stream walks the key's root, rows and delegations.** Kiln keeps
two records of what a completed substitution bound (Kiln `spec/ast.md` §18.14.2,
§18.14.10). The rows say what each dependent name written in what the match
substitutes bound to: one row per lookup, made where the substituter
resolves the name. The root is what the substitution built, where a reader
sees the selections no written name has a row for: a constructor, a
conversion, an implicit step. The unit reads each for what it holds (design
267r). Neither replaces the other.

```text
stream := k: uv, form: uv 5, outcome: uv, [deduced: list<ArgView> for k=1],
          slots: list<Slot>, rows: list<Row>, edges: list<Edge>,
          attempt when outcome is Failed or Rejected
Slot   := 0 not reached | 1 failed | 2 list<Root>
Root   := 1 expression: the expression as a child (§6), operands
        | 2 type: the type's digest, operands
        | 3 template: ArgView
        | 4 value: ArgView
        | 5 pack: indeterminate (substitution/pack-root)
operands := count, then each entry as an operand unit writes it (§2.4);
            a bound in a root is an entry of site 3
Row    := entry: uv, role: uv, flags: uv, what
what   := 1, ref (the entity), then 0 or 1 and a ref (what lookup found,
             when it is not the entity: a using-shadow, a template)
        | 2   a built-in operator
        | 3   still dependent after the substitution
        | 4   unsuccessful or indeterminate lookup (see below)
        | 5   indeterminate (substitution/row-namespace)
Edge   := 1, kind: uv, ref (target template), target discriminator digest
        | 2, kind: uv, ref (target template), [parameter position for k=3 or 6]
        | 3, kind: uv, ref (target template), indeterminate (substitution/delegation-unlinked)
```

A trace of the unit (`spec/verify.md` §6.1, `Trace::sections`) cuts its
stream at `head` (`k`, `form`, `outcome`, `deduced`), `slots`, `rows`
and `edges`. It also marks `attempt` for a failed or rejected substitution. The sections
are trace only, not hashed; tests use them to say which section carries
a difference (design 267r2 §3 step 6).

**Rows.** The rows of `subst_rows(key)`, in Kiln's order, which is the order
the substitution reached the names and depends on the pattern and the
arguments only (Kiln §18.14.4). `entry` numbers the row's pattern entry
within the unit, from 0, in the order of each entry's first row; no source
position is written. `role` is the entry's role. `flags`: bit 0 the row was
reached through an alias template the pattern keeps as its expansion
(`SUBST_EXPANDED`), bit 1 rewritten, bit 2 reversed (an operator's). The
entity and what lookup found are each a `ref` (§4), so a rule maps them as
it maps any reference. A row whose entity is a namespace or a namespace
alias is `what` 5 and makes the unit indeterminate
(`substitution/row-namespace`): a dependent lookup names no namespace, so
the record is not one this unit knows how to read. Completed matches
omit the lookup provenance as for a specialisation's own row (§2.4).

A real instantiation the match triggers is not the match's: its names are
rows of its own specialisation and are read by that specialisation's units.
In `typename E3<T>::type`, what `E3`'s member typedef binds is in the units
of `E3<n::S>` (`n8_member_typedef_underlying`). When Kiln keeps an alias
expansion in the match, its rows carry the type-id's bindings. When it
links an Alias key, that key carries the bindings in the alias template's
own written coordinates (`n8_alias_underlying`).

**When the rows are not whole.** A `SpecMiss` whose `spec` is `D` (Kiln
§18.9.1) makes every substitution
unit of `D` indeterminate (`substitution/row-miss`), in addition to §2.3's
handling of the miss. A row with no entity that is neither built-in nor
still dependent is `substitution/row-unresolved`, except for the row at a
failed attempt's recorded failure point.

**Failed and rejected attempts.** A committed `Failed` key's identity
is independent of outcome. PartialMatch, Alias, DefaultArg, NttpType and
Deduction can have this outcome. Deduction can also be `Rejected`, after reaching
substituted evidence before rejection. The stream records the outcome,
the failure point for `Failed` (`subst_fail`), not-reached entries and
after-failure suffix, delegation identities and linked outcomes, and
each reached row's lookup method, found declaration, naming class,
using-directive, ADL set and routes (Kiln §18.14.12). References and child
arguments use mapped entity keys. The ADL set's associated namespaces are
written one entry per mapped scope: two namespaces a rule maps to one key
(a namespace the edit split) are one entry, with their bringers united, so
the split alone does not change the attempt
(`subst_partial_match` `attempt_adl`). That is so where only owned code
opens both. If a read-only file opens the destination of a class that
moves, the entry is written from the namespace's own view and so has the
dependency's key too: the attempt differs, whether a lookup finds
something there or not (`verify.md` §8). A complete route set names each
candidate lookup found and the namespace it was found in, so a candidate
the moved half adds changes the attempt. An incomplete one (its flag is
written with it), as where many using-directives lead to one namespace,
names none, and only the entries can show such a candidate. Region
entries use the ordinal, kind and parameter position from `subst_region`. An entry outside the region
refuses with `substitution/attempt-entry`. A missing failure point or a
failed-child index without a linked key refuses with `substitution/failure`.
`Rejected` has no failure point. `subst_diverged` refuses with
`substitution/diverged`. The key and its
linked delegations still require a complete account, and `SpecMiss`
continues to refuse. For a Deduction key, `subst_region` gives the
function template's declaration-pattern coordinates: template-head
parameter parts, `Explicit`, `ReturnType`, `ParamType` by parameter
position and `Noexcept` (Kiln §18.14.11 and §18.14.12, WP-4742). A
Deduction row or failure entry outside them still refuses with
`substitution/attempt-entry`. Kiln leaves a Deduction key's not-reached
and after-failure lists empty. Flag bit 3 marks the attempt for §4 step 3
of `spec/verify.md`. For that step the walk also gives each attempt unit
the holders of the places Kiln links its key to (`Output::attempts`, part
of no digest; `spec/landed/verify/WP-345.md` §2, WP-391, WP-298): a
place proves when its row records what the construct selected, a
function or a built-in operator (a well-formed `REF_BUILTIN` operator
row, a specialisation's `SPEC_BUILTIN` row of an operator entry), and
its holder is the row's enclosing declaration or the specialisation.

**What a root is read for.** Its result, slot by slot (canonical types and
values), and its expressions: every `decltype` and `typeof` operand,
expression argument, `noexcept` operand and, in a root, every bound is an
operand entry, read by the ordinary expression walk. A value Kiln computed
from an expression it does not keep (`Slot::Folded`) makes the unit
indeterminate (`substitution/folded`). The match also substitutes the
partial specialisation's own non-type parameter types (Kiln WP-4210).
Kiln WP-4246 carries them in trailing `Type` slots, read by their tag.
A head expression operand with missing evidence can still refuse
(`substitution/head-operand`). Its names remain rows.
`substitution/head-operand` is
wider than the bindings it protects: a literal in such a type is an
operand and refuses (`head_literal_operand_verifies_once_kiln_kr267r2_lands`).
Slip does not decide which expressions can hold a selection.

A written argument of the partial specialisation occupies an `Args`
slot. It holds a list (a pack expansion's elements, possibly none), so
each reached `Args` slot is a list of roots. A type root writes the type's
digest and then the operands its holders carry (§2.4's walk, which
stops at a substituted parameter, at a typedef or alias's underlying
type and at a deduced type), so the written arguments of an alias
specialisation in a slot (`void_t<typename T::X>`) are read: the
binding of `T::X` is in the unit even though the slot's canonical type
is `void`. The left-out facts of a root of one `Type` slot are read
from the root as the key's run built it, where Kiln keeps it and its
record is not order-dependent (Kiln §18.14.13, `KeySpelling::root`):
the slot's digest stays canonical (`digest-kinds.md` §4.4 "Spellings",
rule 3 (d)). A Type or Expr slot holds one root. An alias has one Type
slot. A non-type parameter type has one Type slot, the substituted and
checked type (Kiln §18.14.10). A default has one Args slot with its
converted argument. A failed alias, default or non-type parameter type
and every deduction attempt have an empty root (Kiln §18.14.12). A
satisfaction check has the ordered expression slots of the atom checks,
including failed substitutions and short-circuited atoms. Its answer
(`Substituted` or `Unsatisfied`) belongs in the stream.

**Delegations.** Each recorded target is written as a mapped identity.
Tag 1 names a committed key. Tag 2 names a target Kiln proves trivial
(`is_delegation_trivial`). Tag 3 names an unlinked target and refuses.
The encodings are sorted bytewise and deduplicated. The target's own
unit owns its rows and roots, even when several keys name it.

**The key's account.** The unit requires a present zero on its own
key and on every key reached through recorded delegations (Kiln
`SubstKey::unaccounted()`, §18.14.11). Two causes name what is missing
(WP-341): a positive account, a delegated key that diverged, or a
delegation without a key that Kiln does not report as trivial is
`substitution/unaccounted` (Kiln declares bindings it did not record);
an absent account (`unaccounted=?`, `SUBST_NO_ACCOUNT`) on the key or a
delegated key is `substitution/no-account` (Kiln has no count at all).
Both are raised whatever the outcome.
`substitution/outcome` means one thing only: an attempt's outcome that
Kiln's `SubstOutcome::allows` does not permit for the key's kind.
The first cause of a failed or rejected attempt stays where it was: an
explicitly divergent attempt's is `substitution/diverged`; one whose
outcome the kind does not allow has `substitution/outcome`; another with
an incomplete account names the account first, ahead of a `SpecMiss` on
the same template (until WP-341 it said `substitution/outcome` there).
An account-complete attempt with a `SpecMiss` reports
`substitution/row-miss`. The other causes follow (§10 "Every cause is
kept").
A zero own account with an unlinked direct edge increments
`digest.substitution.account_disagree`.

**What a partial match's Args slot holds.** An `Args` slot holds each
argument as the substitution built it, before its conversion to the
parameter's type (Kiln §18.14.10). A non-type argument is therefore the
expression as substituted, not the converted value; the value is in
`disc`, which holds the canonical, converted arguments.

**What fails closed.** A sentinel is a derived unit, kind
`substitution`, parent the root, name `substitution(0)`, indeterminate
(0 is no Kiln kind, so a sentinel never shares a key's name):

| When | Cause (`Unaccounted`) | One per |
|---|---|---|
| the image has no keys | `substitution/off` | image |
| `Unrecorded::PrefixKeys` | `substitution/prefix-keys` | file |
| `Unrecorded::ModuleKeys` | `substitution/module-keys` | file |
| `Unrecorded::ModuleKeysLeftOut` | `substitution/module-keys-left-out` | module |
| `subst_keys_complete()` false and none of the three | `substitution/incomplete` | image |
| a `Deduction` key with a completed outcome | `substitution/kind` | kind |
| a `specs()` row marked Alias, DefaultArg, Satisfaction or NttpType as reached without a key scope | `substitution/unkeyed` | marked kind |
| a key whose `D` is local | `substitution/local` | image |

The reader reads every outcome Kiln's `SubstOutcome::allows` permits for
a kind (Kiln §18.14.3): PartialMatch, Alias, DefaultArg and NttpType keys
that are `Substituted` or `Failed`, Satisfaction keys that are
`Substituted` or `Unsatisfied`, Deduction keys that are `Failed` or
`Rejected`, and BaseClause, VarInit and ConstexprBody keys that are
`Substituted`. Kiln commits no
key for a successful deduction, so a completed Deduction key is the one
kind it refuses. An NttpType key
(Kiln WP-4720, §18.14.1) is the substitution of a non-trivial dependent
non-type parameter type at a template's prior arguments. A BaseClause key
(Kiln WP-4986 and WP-4994, §18.14.11) is the substitution of a class
template specialization's, or a member class's, base-clause that has a
pack expansion or a base type Kiln does not prove pure. Its arguments are
the specialization's, it has no parameter position, and its root holds
one `Type` slot per substituted base class. A key that reads an inherited
member through such a base delegates to it; the delegation is never
trivial, so it writes the target's discriminator. A VarInit key (Kiln
WP-4996, §18.14.11) is the substitution of a static data member's or a
variable template specialization's value-dependent initializer, a
ConstexprBody key the instantiation of a dependent `constexpr` or
`consteval` function's body for constant evaluation. Their arguments
are the specialization's (or the enclosing class specialization's), they
have no parameter position, and their root is empty: what the
initializer or the body bound is in the key's rows and delegations.
Kiln commits either only when its own account is 0, under its closed
grammars (default-deny); a key that reads such a variable or evaluates
such a call delegates to it. A key or
delegation Kiln marks incomplete still refuses, through the account
(`substitution/unaccounted`, `substitution/no-account`) or its divergence
mark (`substitution/diverged`, Kiln §18.14.11 and §18.14.12). It checks
all four `SpecUnkeyedKind` marks. The `NttpType` key and unkeyed mark
share subject 6, with separate causes. A delegation to a committed
`NttpType` key writes that key's discriminator, as any linked target.
A delegation Kiln certifies as trivial records its parameter position,
as for `DefaultArg`.
The exhaustive dispatches require a reader decision when Kiln adds a
kind. A pin move checks per-kind committed keys and units against Kiln's
counts and checks the positive unkeyed marks on the corpus.

A keyed table gap makes the table "not whole" for two other readers
(WP-267 review N-2):
- `<order>`'s operand unit writes its `kiln/written-refs-not-recorded`
  entry (§2.4, L0) when any gap is recorded, the keys' own gaps
  included;
- relaxation's `written_refs` and `pattern_nodes` checks (`relax.rs`)
  require `unrecorded()` to be empty.

A keys-only gap (`PrefixKeys`, `ModuleKeys`, `ModuleKeysLeftOut`) so
refuses more than the substitution units alone would. No reader takes it
for a whole table.

A `PrefixKeys` gap names how many files the prefix holds (Kiln's file
ids below that count): one sentinel per such file, by its path.

Inside a unit, these make the unit indeterminate:
- a root slot of an unknown tag or a root count that disagrees with the
  Alias, DefaultArg, NttpType or Deduction contract, a BaseClause slot
  that is not `Type`, or any VarInit or ConstexprBody slot
  (`substitution/root-tag`);
- an argument a root cannot hold, including a DefaultArg Args slot with
  other than one argument (`substitution/root-argument`);
- a DefaultArg parameter without a recorded position (`substitution/parameter`);
- an unreadable typed Deduction identity (`substitution/deduction-key`);
- a root element that is a pack (`substitution/pack-root`). Kiln writes
  a pack expansion's elements flat in the slot's list, so none occurs at
  the pin.
- a miss Kiln notes for `D` (`substitution/row-miss`);
- a row with no entity, built-in mark or dependent mark
  (`substitution/row-unresolved`);
- a row whose entity is a namespace or a namespace alias
  (`substitution/row-namespace`);
- an incomplete account (`substitution/unaccounted`, or
  `substitution/no-account` when there is none; "The key's account"
  above);
- an attempt's outcome the kind does not allow
  (`substitution/outcome`; "The key's account" above);
- an explicitly divergent attempt (`substitution/diverged`);
- an attempt's evidence that cannot be read (`substitution/failure`:
  no failure record, a failing child without a key, a deduction edge
  without its step; `substitution/attempt-entry`: an entry from another
  pattern);
- a row of a failed or rejected attempt whose argument-dependent lookup has a
  recorded set that Kiln marks as not whole (`substitution/lookup-incomplete`;
  WP-802). The marks are `FOUND_INCOMPLETE_*` on the set's candidates, among
  them `not-searched`: one compiler searches a namespace and the others do
  not, as for a friend of a namespace that is not associated. What is
  missing can differ between two equal records. The cause is in the class
  `unaccounted` and not among the waivable ones (`verify.md` §4 step 5 R3),
  so verification by outcome refuses it, with equal units too. The set of a
  completed key's row is not read here;
- a value in a root whose expression Kiln did not keep (`substitution/folded`);
- an expression operand in a non-type parameter type of `D` that the match
  substitutes (`substitution/head-operand`).

A key whose `D` is local (WP-153 §6.4) has no parent key. It is counted
(`digest.substitution.local`) and fails the translation unit closed with
one `substitution/local` sentinel. No partial specialisation can be
local, so a `PartialMatch` key never is.

A key whose `D` has no key otherwise (more than 200 enclosing scopes, a
key cycle) is written under the root. It carries the cause of `D`'s key,
and `substitution/parent` when there is none.

**Comparing.** As any derived unit: on both sides, unequal is a
`derived_changed` finding of the substitution unit. A failed or rejected
attempt on one side only is a `derived_changed` finding, as is a key that
changes outcome with the same identity. A completed key on one side only
has no finding of its own (WP-153 §3.9). Successful deductions commit no
Deduction key. Their bindings still go through the specialization rows.

An ambiguous probe can complete two partial matches and commit both
keys on one side only. The keys alone give no finding. Since Kiln
WP-4530, the pairs `subst-failed-class-partial-ambiguity*` also carry the
discarded probe's reached lookup miss on one side. That operand is
indeterminate (`kiln/spec-row-miss`) and the pair refuses. A later
explicit specialisation does not erase the earlier lookup record.

**Limits.**
- `inherited-default-key-collision` (Kiln WP-4651). Inherited defaults
  can have two committed keys for the same owner, prior arguments and
  parameter position. Both are written and the shared key refuses through
  a collision. A producer key with an absent account also remains
  indeterminate.
- `substitution-delegations-unkeyed`: a delegation without a key or
  Kiln's trivial-target proof refuses through `substitution/delegation-unlinked`.
  A linked target with a nonzero account still gives
  `substitution/unaccounted`, and one with a missing account
  `substitution/no-account`.
- `substitution-rows-not-read-by-relocate`: relocate's class-A test
  (`requalify/rows.rs` `is_adl`) reads `specs()` rows and not a key's
  rows (`SubstRef`). A name found by argument-dependent lookup only in a
  partial's matched arguments is not seen as ADL there, so relocate
  plans no requalification for it. Verify still reads the substitution
  unit: the outcome is a refusal, not a wrong answer. The follow-up is
  for relocate to read keyed rows.
- An equal pair cannot change the spelling of an operand inside a
  partial's matched arguments. Operands are written in the unit (§2.4,
  site 4), so `subst-partial-match-sugar-operand` is an order swap, not
  the respelling WP-153 §8 proposed.

The operand counters (§12, `digest.operands.*`) count a substitution
unit's inline entries as they count an operand unit's.

The counters are in §12.

## 3. Keys

A **key** identifies an entity independently of the parse, of source
positions and of the translation unit. It is structural: an entity's key
contains the key of the entity it is a member of.

A key holds names only. That an entity's parent chain passes through an
unnamed namespace, or through a namespace opening with a `visibility`
attribute, is in the key as a name and nothing else: a rule rewrites the
chain (§3.4), and what the chain gives the entity besides names (the
linkage of its name, internal under an unnamed namespace; the visibility
a namespace opening gives its symbol) is written in the entity's own unit,
as the post-image has it, by the row `enclosing` (`digest-kinds.md` §1.7,
WP-113). A rule therefore moves an entity's name and never its linkage or
its visibility.

```
Key    := kind:   KeyKind
          parent: Parent
          name:   Name
          disc:   opt<digest>

Parent := root = 0                 the global namespace
        | c_linkage = 1            entities with C language linkage: one entity whatever namespace declares them
        | builtin = 2              entities the front end declares itself
        | unit = 3, id: KeyId      the enclosing namespace, class, function or template

KeyId  := H("slip.key.v1", Key)    the tagged digest of spec/model.md §3
```

`KeyKind`, `Name` and what `disc` holds for each kind are tables of
`digest-kinds.md`. The rules they follow:

### 3.1 Names

A name is an identifier; an operator (by Slip's own operator table, not
Kiln's numbering); `constructor`; `destructor`; a conversion function (with
the digest of the type converted to); a literal operator (its suffix); a
deduction guide; `anonymous` (the unnamed namespace); or one of the forms of
§3.3 and §4.3 for entities without a name.

### 3.2 Discriminators

`disc` distinguishes entities that share kind, parent and name:

- a function: the digest of its signature — parameter types, variadic,
  cv- and ref-qualifiers, explicit object parameter; and, for a function
  template, its template head and return type as well; and the trailing
  requires-clause if any ([over.load], [temp.over.link]). A function with C
  language linkage has no discriminator.
- a template: the digest of its template head.
- a specialisation: the digest of its canonical template arguments; its
  parent is the template's key.
- a partial specialisation: the digest of its template head and argument
  pattern.
- a using-declaration: the key of the scope its qualifier names.
- a using-shadow: the key of the entity the name stands for.
- a deduction guide: the template deduced, then as a function.

A non-template function's return type is not in its key: changing it
changes the unit, not which entity it is.

A discriminator is the tagged digest `H("slip.disc.v1", stream)` of a
stream of its own, written with the encodings of §4: its entities are
`Ref`s and its types type digests, so it maps under relocation (§3.4)
with everything else.

### 3.3 Entities without a name

- An unnamed class or enumeration at namespace or class scope is named by
  the first name its declaration introduces: the typedef name it is given
  for linkage, else its first declarator, else its first enumerator, else
  (an anonymous union) its first member. Failing all of those it is named
  by its ordinal among the unnamed types of its scope. A name-independent
  declarator or member (`struct { int a; } _;`, `union { int _; };`,
  P2169) names nothing, since a scope may hold several: it is skipped, and
  the rules after it apply.
- A declaration that introduces no name at all (§2.1) is **keyed by
  content**. Its `name` is `content`. Without an operand unit, `disc` is
  the unit's own digest. With an operand unit (§2.4), `disc` is
  `H("slip.content-operands.v1", unit digest ‖ operand digest)`, in that
  order, two fixed-width digests from the same walk. Each contributes its
  cause to the key. The two units retain their separate streams and
  digests. Both digests use the mapped references of this image.

  For example, `static_assert(Same<It>::value)` and
  `static_assert(Same<Jt>::value)` can both name the same canonical
  specialization while the written template arguments name different
  types. Previously their operand collision prevented the walk from
  losing that distinction. The two owner keys now distinguish it directly.
  Changing one argument removes one pair of keys and adds another.
  An exact repeat in the same scope is one unit with one operand unit.
  Adding or removing a declaration never renumbers a neighbour.

### 3.4 Mapped keys

Every `KeyId` in a digest is a **mapped** id: computed under a relocation
table `R` given to the walk. `R` is a list of rules

```
Rule := parent: Parent, kind: KeyKind, name: Name, disc: opt<digest>    an entity as the walk finds it
        to_parent: Parent, to_name: Name                                what it is to be called instead
```

A rule's parents are `Parent`s, not bare ids: an entity of the global
namespace has the parent `root`, and relocating a top-level namespace is
the first use of a rule. `parent` is in mapped terms (`verify.md` §2.1).

and the mapped id of an entity is computed bottom-up: map its parent and
everything in its discriminator first; if a rule matches the resulting
(parent, kind, name, disc), replace parent and name by the rule's; hash.
Three kinds of key take another entity's name as the rules map it
(WP-103), so that one rule renames what the source cannot rename apart:

- a specialisation and a partial specialisation are named by their
  template (§3.2): a rule that renames a template renames them with it,
  as their parent, the template's key, already is. No rule matches a
  specialisation itself (`verify.md` §2.1);
- a member instantiated from a pattern member (a member of an implicit or
  explicit instantiation of a class template, a member template's
  instantiation, an explicit specialisation of a member), the link Kiln
  records as `instantiated_from`, is named by the pattern member, through
  the whole chain of patterns (a member of a nested class template's
  instantiation takes its pattern's name, which takes its own pattern's).
  The link is asked of every declaration of the member's redeclaration
  chain, not of its representative only: a friend defined in a class
  template and declared again at namespace scope follows its pattern
  whichever declaration comes first. A friend declaration in a pattern
  that does not define the function (a function defined elsewhere and
  befriended) is not followed: the function keeps its own name and its
  own rule. Two patterns that define one function cannot both be
  instantiated in a valid program (a redefinition), so a chain leads to
  at most one pattern with a definition; were two to give different
  mapped names, the key is indeterminate (`key/patterns-disagree`).
  A member of an explicit specialisation of the class is declared in that
  specialisation, has no such link, and keeps its own name: it needs its
  own rule. No source renames an instantiation's member apart from its
  pattern's, so a rule on an instantiated member is accepted only where
  it says what the pattern says (WP-119): a rule that matches the
  member's **plain** key (its own name, parent and discriminator mapped)
  and produces exactly the key following gives (the patterns' mapped
  name, with the plain key's parent, kind and discriminator) gives the
  member that key, and the member is counted in that rule's `via`
  (`verify.md` §9.1); a rule on the followed key is then not applied
  after it (a table maps a key once). Any other rule on the plain key
  (another name, or the pattern's name under another parent), and a rule
  that matches the followed key when none matches the plain key, makes
  the key indeterminate (`key/rule-on-instantiated-member`). Such a rule
  is how a function defined as a friend in a class template and declared
  at namespace scope is renamed: a unit that does not instantiate the
  class keys the function by its own declaration, which needs the rule,
  and a unit that does accepts the same rule.
  A member follows its patterns only where its own name is eligible to
  be renamed through the pattern (WP-131), and replacing the instance's
  name happens **only where a rule actually changed the name on the
  pattern path** (directly on a pattern or through an outer pattern):
  when no rule changed the pattern's name, the followed key keeps the
  instance's own name (even when the pattern's unmapped name legitimately
  differs from the instantiation's, such as a dependent using-declaration
  for an inheriting constructor `using Derived::Base::Base;` or
  `using T::T;`, which Kiln names by an identifier in the pattern and as
  `constructor` in the instantiation). An identifier, an operator,
  `constructor`, `destructor`, a literal operator, `deduction_guide`, and
  `unnamed_by` of one of those follow their patterns; a member whose name
  is a **conversion** name does not take its pattern's name: the name is
  the type converted to, which is the instantiation's (`W<bool>::operator
  bool()`, instantiated from `W::operator T()`), so the pattern's name is
  another name. No rule renames a conversion function apart from its
  type, and the type digest in the member's own name is already in mapped
  terms: a rule on the type it converts to reaches it there. The same
  holds of `unnamed_by` of a conversion name (a class whose declarator is
  name-independent, named by its first member, a conversion function,
  P2169), of a `local` number (it counts the instantiation's own local
  types: a discarded `if constexpr` branch of the instantiation declares
  none, and one expansion statement instantiates its local class once
  per element, each a distinct entity) and of an `unnamed_ordinal` (it counts the scope's own unnamed
  types). Such a member is keyed as an entity that follows no pattern:
  a rule that matches its plain key applies to it as to any key, and the
  checks above are not made. A rule whose name is a conversion name comes
  from one declared change, a `relocate` of a conversion function with
  `=` (`slip declare` gives a new name only to an identifier): it moves
  that conversion function, and matches its key, as for any entity. A
  declared relocation of a conversion function with `=` inside its own
  class is an identity line, which `slip declare` refuses (`verify.md`
  §2.1, "One way to each key"; the fixture
  `rules/inert/conversion-rule-on-instantiated-member` shows the
  refusal);
- a decomposition is named by its first binding (digest-kinds §5.2),
  as the rules map the binding.

Every other name made from another entity's holds the plain name, as
written in the post-image: `unnamed_by` (an unnamed class or enumeration
named by a typedef or a declarator, `verify.md` §2.1), an unnamed field
or variable named by its anonymous class, and a using-shadow, which has
the name it is written with (its discriminator, the key of the entity it
stands for, is mapped as any key is).
With `R` empty this is the identity, which is what the map phase uses.

**A rule that matches nothing changes nothing** (WP-131). For every
translation unit, the walk under a table none of whose rules matches a
key of that translation unit (a rule's `(parent, kind, name, disc)` is no
entity's, its parent and discriminator mapped) gives the units, keys,
digests, flags, causes, names and counters of the walk under the empty
table, whichever files are read-only; and, when no rule produces a key
of that translation unit either (`verify.md` §9.1: an entity whose key
is the key a rule produces counts `direct` for it, matched or not), no
rule has a use (`via` and `direct` 0). The exception is `digest.bytes` (§12),
which measures work: a walk under a non-empty table keys a namespace in
the view of a member of the other ownership and computes a pattern's key
again for its mapped name, and counts those bytes, whether or not a rule
matches; it is never smaller. Every route the walk takes only under a
non-empty table (following a pattern, a mapped name, a namespace keyed in
a member's view, the collisions among mapped keys, the ownership of an
entity) must therefore give the answer of the empty table when no rule
applies. A table is no reason for a key to differ; only a rule that
matches is. `crates/slip_digest/tests/inert.rs` holds it over every
source of the crate's pair and rule tests.
Verification digests the post-image with the rules that undo the declared
relocations, so that a relocated entity, every member of it, every type
that mentions it and every signature that contains it get the keys they had
before, and the two digests are compared for plain equality. Where the
rules come from, and why this is sound, is `verify.md`. A walk under
rules also counts how each rule was used, so that a run can check that no
observer still has a renamed entity under its old name (`verify.md` §9).

**Ownership and existing entities.** With rules the walk is also given
which files are read-only (`verify.md` §2, `Declared.files`;
`Options::read_only`, a predicate over the image's files that the caller
makes: every file read-only when the caller has none, so that every key
is the key of the empty table), and which owned entities were already in
a rule's target (`Declared.existing` and `Declared.existing_local`,
WP-144; `Options::existing` and `Options::existing_local`). A rule
matches only a **mapped** entity (`mapped(e) := owned(e) && !existing(e)`),
and the namespaces that enclose a namespace member are mapped only when
the member is mapped; a dependency entity (one with a declaration in a
read-only file, by its expansion location or its name token's spelling
location, a file read-only per inclusion when its include chain passes
through a read-only file; a specialisation of such a template; an
implicit member of such a class) or an existing entity keeps its own name
and its namespaces theirs, with only what its discriminators mention
mapped. (Because a rule's parent is written in mapped terms without the
existing lists, a rule on a member of an existing entity cannot match
either and fails closed; `verify.md` §2.1 limit 1,
`rules/existing/member-of-existing-renamed`.) An owned entity every
declaration of which was **made by instantiation** (a hidden friend Kiln
declares in an instantiation of a class template: a member of the
namespace, [namespace.memdef]/3, that no declaration in source writes) is
named by neither list, and is existing iff the class each of its
declarations was instantiated in is (WP-172: starting from the
declaration's lexical class, climbing semantic contexts (`ctx()`) through
enclosing classes and from each class specialisation to its template to
the first class or class template keyed directly under a namespace,
`Walk::instantiating_class`; not existing when there is none). The
definition and the reason are `verify.md` §2.1 "Rules rename
owned entities only" and "Entities that were already there". "Map its parent"
above is therefore: a parent that is not a namespace has its own key; a
namespace parent is mapped from the point of view of the entity being
keyed: the same namespace can have two keys in one walk, one in the
**mapped** (owned, moved) view and one in the **unmapped** (dependency or
existing) view, and its own unit has the key of its own view. Likewise,
a stream row that writes an enclosing namespace scope
(`ColdDeclData::lexical_ctx`, WP-209) writes that namespace — outside
probe writing (`probe == 0`) and numbering mode, where it falls back to
`write_ref` as probe-writing rule (a) requires — in the same
view — mapped or unmapped — as the entity's semantic parent chain uses
for its enclosing namespaces (`Walk::key_namespace_view`; for an entity
with C language linkage, whose key's parent is `c_linkage`, §3.4's
C-linkage membership view for that declaration — mapped iff the
declaration lies in an owned file and its semantic enclosing namespace
is not listed whole — and if no anchor exists, which is unreachable for
valid C++, asserting in debug builds and marking the unit indeterminate
with `Unaccounted("lexical-ctx/no-view")`), rather than
in the namespace's own view: an out-of-line member defined inside a
namespace opening (`namespace acme { int C::f() {…} }`) writes the
opening in the mapped view when its class moves and in the unmapped view
when its class stays (existing or dependency), whatever `Declared.existing`
holds, while any real lexical change (moving to file scope, to another
namespace's opening, or into an unmoved namespace) still differs.

**A namespace's unit in each view** (WP-140, WP-144, WP-223). A namespace is
owned iff none of its openings lies in a read-only file (`verify.md`
§2.1); any named namespace (owned or not) is **listed** iff its probe key
is in `Declared.existing` or its enclosing namespace is listed; it has a
**pre-existing owned opening** iff some owned opening (`in_owned_file`)
of it lies in a file `F` such that `(U(ns), F)` is in this observer's
active `existing_openings` (the subset of `Declared.existing_openings`
present as an owned opening in this observer's own pre-image; presence-only:
never sets `listed` and never makes any member existing); it
**stays** iff it is listed, has a pre-existing owned opening, holds an
existing member, or holds a nested namespace that stays. Its **own view**
is the mapped view iff it is owned and does not stay (`owned && !stays`);
otherwise its own unit is keyed in the unmapped (dependency) view. It has
a unit in the **other** view too when that view exists. **A view of a
namespace exists iff a member of that view exists in it**, where a member
is (a) an entity whose semantic parent is the namespace, declared by the
source or made by the compiler inside a written namespace (the implicit
`std::align_val_t` when `std` is opened in source; a namespace whose every
opening is compiler-implicit, such as `AArch64`'s hidden `std` around
`std::__va_list`, has no owned entities and is omitted from namespace
views and `E(k)` below, WP-251); an entity with C language linkage, which is keyed
under `c_linkage`, is a member of every namespace one of its declarations
is in, through linkage specifications, as lookup finds it there (WP-141
second review F1; mapped iff the declaration is in an owned file and the
namespace is not listed whole), (b) a written content-keyed declaration
(using-directive, namespace alias, using-declaration, `static_assert`),
or (c) a nested namespace, named, inline or unnamed, one of whose views
of that view exists. A read-only opening (decided per inclusion,
`in_owned_file`, WP-144), a namespace listed whole in `Declared.existing`,
or a namespace matching an entry of this observer's active subset of
`Declared.existing_openings` (`verify.md` §2.1: the entries whose
opening this observer's own pre-image has) holds in the unmapped view
even when it is empty (Addendum A4, WP-144, WP-223: what a dependency
opens or what was already there, lookup finds); an empty owned opening
is nothing (what a transform leaves behind) unless it matches an entry
of this observer's active subset; a declaration the compiler makes
that is no entity (the using-directive an unnamed namespace implies) is
nothing. The predicate
is decided from the declarations of the image, never from what the walk
keyed (`Walk::ns_holds`, one function for this unit and for `E(k)` below;
WP-141). The **mapped** view applies the rules along the chain; the
**unmapped** view applies none. So an empty owned opening, one that holds
only empty nested namespaces, or one that holds only an explicit
specialisation (keyed under its template, not under the namespace) holds
nothing (WP-140 review F3, the definition of `docs/wp/WP-141.md` Addendum
A4; fixtures `tests/rules/views/untouched-*`). The unit in the other view
is written only when its key differs from the namespace's own key, so
that a table that maps nothing adds none (and the dedup below is not
relied on). It has the namespace's **one digest**, the digest of its own
unit, and the own unit's cause. That digest holds the facts of the
namespace over every opening, and no fact of one opening's declarations
(WP-261, `docs/design/notes/261-view-attributes.md`): the `inline` bit
(set if any opening says `inline`) and the namespace's attributes by
class (`spec/digest-kinds.md` §10.1, "A namespace"): `visibility` and
`type_visibility` are not written, since they apply to the declarations
of their own opening and each such declaration's unit writes the pair
it takes (row `enclosing`, `spec/digest-kinds.md` §1.7); `deprecated`
and `unavailable` are a set over the openings; every other attribute is
written per opening, marked by whether that opening is the namespace's
first (an `abi_tag` is read on the first opening only). The digest is not
per view: a fact that one view's openings hold (an `inline` written only
by the dependency, a `[[deprecated]]` added by an owned opening) changes
what the other view's members mean (`spec/landed/digest/WP-140.md`, why
option A, a digest per view, was rejected; fixtures
`tests/rules/views/inline-reopened-plain`, `deprecated-owned-opening`,
`deprecated-dependency-opening`,
`existing/shared-detail-deprecated-opening`,
`existing/shared-detail-inline-opening`). So a `visibility` or `type_visibility` on a
dependency's opening, on the moved opening, or on both, kept as it was
for each declaration, leaves the views' units equal
(`views/visibility-readonly-opening`, `visibility-both-openings`,
`visibility-owned-opening`, `type-visibility-readonly-opening`,
`type-visibility-owned-kept`), and a declaration whose opening's
visibility changes is changed itself (`views/visibility-swapped-openings`).
Stated limits (all fail closed unless noted): a `deprecated` on one side
of a split only is a difference; namespace deprecation is read as a set
over openings, while clang warns from the latest opening before each use
(clang++-19 on `review-probes/261` `cxx/e2.cpp`: `namespace
[[deprecated("a")]] n { int a(); } namespace n { int b(); } int u1() {
return n::b(); }` emits 0 warnings, while `namespace k { int a(); }
namespace [[deprecated("k")]] k { int b(); } int u2() { return k::a(); }`
emits 1 warning; reordering `[[deprecated]]` between two openings of one
namespace therefore verifies plainly, which is diagnostics only — under
`-Werror=deprecated-declarations`, and for `unavailable` reordered the
same way, Kiln diagnoses the post-image as an error and verify fails
closed as `not_parsed`, pinned in `slip_cli/tests/verify.rs`
`wp268_p4_deprecated_reordered_*` and
`wp268_p5_unavailable_reordered_not_parsed`, WP-268); an attribute of the
third class on a dependency's opening rejects a split unless the moved
part's openings carry the same groups; a tag written on a reopening
(which clang ignores) still has to match by position. So a move into a
namespace that a
dependency also opens or that already holds existing owned code compares
the mapped view's unit with the pre-image's namespace (`verify.md` §2.1).
A view unit is **named** by the name its key denotes and the namespace it
is a part of: `legacy (the moved part of acme)` when the namespace stays
(WP-144; its existing members are owned and are not in that part),
`legacy (the owned part of acme)` when it does not stay (a dependency
namespace), and `acme (the dependency's part of acme)` for an unmapped
view unit (review F4), in findings, record errors and `slip units`, and
`slip declare` takes that name. **Units are only added**: no key, digest
or cause of another unit moves (no member's key, and not the own unit's),
and no pre-image (digested under the empty table) has a unit in a view.
The view key's cause and a view key that cannot be formed are guards: a
namespace key's cause and errors are made of its names' and its parents',
the same namespaces' in either view, so the view key's are the own key's,
which the own unit already has (`units::view_units`). A **reference** to
a namespace is written as the next paragraph says (WP-141).

**A reference to a namespace** (WP-141, build A; WP-144). A namespace is
referred to by a view key. With one view key there is nothing to choose,
and the reference is `Ref::unit` of the own key, as anywhere.

*Named to find members*: the scope of a using-declaration in its key,
the qualifier of a name left unresolved when the qualifier is a
namespace, in a stream or in a profile, and the qualifier of a qualified
concept-id. Take the declarations the lookup found (the
using-declaration's shadows, each as the entity it stands for; the
unresolved name's set; the concept). Each gives the key of the part of
the named namespace that holds it, by its **route**, in this order:

1. a member of the named namespace or of its inline namespace set: its
   own view (`mapped(e)` for a non-namespace entity, `ns_own_view(e)`
   for a namespace);
2. else, reached through using-directives written in the named
   namespace or its inline set, followed transitively as
   [namespace.qual] follows them: the view of each such directive
   (`mapped(d)`, decided per inclusion), both keys if both;
3. else the route is not known (it came through a using-declaration,
   whose shadow Kiln does not keep in a found set): every view key, and
   the counter `digest.ref.namespace_route_unknown` counts it. The
   shadow is never guessed by searching the namespace.

The keys are sorted and duplicates removed. One key is written as
`Ref::unit`. Two or more, or nothing found (then every view key, and
`digest.ref.namespace_no_referent` counts it), are written as
`Ref::views`: the count and the keys. The route is asked only when the
named namespace has two view keys.

*Named whole*: the namespace a using-directive at namespace scope
nominates, and the target of a namespace alias at namespace scope. (In a
function each is a plain `Ref::unit` with the namespace's own key,
`digest-kinds.md` §2.4.) In a read-only file
(by the path of the file the declaration is written in) it is written
with its key in the unmapped view (its one view key if it has no unmapped
part), never `Ref::part`, and offers no alternate; a declaration entered
through a read-only includer likewise offers no alternate (`Walk::owned`).
In an owned file it has a **reading** for each of its view keys `k`. A
namespace **holds something under `k`** if a view of it whose key is `k`
exists, by the definition of the paragraph above (the same predicate). An
owned opening with nothing in it holds nothing (it enters no `E(k)` and
writes no view unit), yet gives the namespace its mapped view key for
references (WP-143 F3). `E(k)` is the set of namespaces of the image that
hold something under `k`, omitting any namespace whose every opening is
compiler-implicit (such as `AArch64`'s implicit `std` around
`std::__va_list`, or an unextended implicit `std` for `std::align_val_t`,
which are derived on demand in §2.2). Even when a directive nominates an
implicitly-defined `std` or a rule targets `std` (affecting only owned
entities), an all-implicit namespace holds no owned entities and is never
split, so any reference to it is plain in any image where it is
all-implicit; once a written
opening extends it, it is no longer all-implicit and remains in `E(k)`
(WP-251). The reference is **whole for `k`** if every
namespace of `E(k)` is named: by this alias; or, for a using-directive,
by the using-directives of the same enclosing namespace **entity** in the
same file, taken together (never by those of another namespace that has
the same mapped key). The reading for `k` is `Ref::unit(k)` if the
reference is whole for `k`, else `Ref::part(k, view)`, `view` the own
view of the named namespace's own unit. The unit is written with the
reading of the namespace's own key. A directive or an alias at block
scope writes one plain reference (`digest-kinds.md` §2.4), with the
namespace's own key, and has no alternate (WP-602; `verify.md` §8). The
namespace is the one it resolves to, so an alias it is written through does
not count.

**Alternates** (WP-143). For an owned whole-namespace reference
(using-directive or namespace alias at namespace scope, `Walk::owned`,
determinate), each other view key `k'` of its target namespace whose
reading is whole for `k'` yields an **alternate** `(alt_key, alt_digest)`
of its declaration's unit, where `alt_key` and `alt_digest` are the key
and digest the unit would have with `Ref::unit(k')` in place of the
written reading (for a using-directive, the content key recomputed from
`alt_digest`; for a namespace alias, the alias's own key with the
recomputed digest). An alternate belongs to declarations, while
`verify.md` §4 step 1a is stated on units: **a unit `(class, file, key,
digest)` has an alternate only if every declaration that writes that
unit offers it** (WP-143 F6; intersection when deduplicating within a
group). An indeterminate unit has no alternate. Under the empty table or
a table that gives no namespace a second view key, no unit has an
alternate.

**Probe writing** (WP-144 amendment 2). To test whether an owned entity
or namespace is in `Declared.existing` or `Declared.existing_local`, the
walk computes its **probe key** `U(e)` without consulting `ns_table`, R1
or R2: `e`'s key formed with namespace parents in the unmapped view and
no rule applied to `e`'s own key, in probe writing. In probe writing:
(a) any namespace named (by `write_ref`, `write_ns_in_view`,
`write_ns_found` or `write_ns_whole`, or as a key) is written by its
unmapped view key, never consulting R1, R2 or `ns_table`; (b) a parent namespace is keyed directly
in the member's view (`key_in(ns, Some(b))`) without reading `ns_own_view`;
(c) any other entity mentioned in a discriminator is written by its own
key formed in probe writing (mapped or unmapped by its own `mapped(e)`);
(d) probe memos (types, keys, views, content digests, constants) are kept
separate from the walk's main memos, and probe work writes no `rule_use`
or `bytes`; (e) when either existing list is non-empty and a probe aborts
(depth limit, cycle, or any cause), the candidate entity's own key
receives that cause so its unit is indeterminate (never `Verified`, even
when the main walk's memo allows the entity's real key to form cleanly;
WP-144 W1). A probe cause reaches a namespace's own key **only** when
that namespace's own classification (`listed`, or `own_view` via `stays`
when owned) depended on the aborted probe — i.e., no clean evidence
(such as a read-only opening, a clean existing member, or a clean staying
child) had already decided it; when it did depend on the abort, the cause
stays on the namespace's key and its members inherit it. Likewise, an
aborted probe's cause propagates to an enclosing namespace's `stays`,
`holds[0]`, or `holds[1]` only when clean evidence did not already decide
that bit, to a mapped view unit / R1 / R2 (`E(k)`) only when `holds[0]`
or `holds[1]` depended on the abort, and to an R1 lookup routed through
an aborted using-directive only when clean directives did not already
route both views (WP-144 MF1). The namespace table is built in two passes
that never re-enter it: pass 1 records namespaces (`owned`, `listed` for
any named namespace owned or not, read-only openings), and pass 2
classifies members and using-directives using probes. Nothing depends on
the order units are walked in
(`tests/ns_holds_order.rs` `wp144_mutual_using_declarations_order_independent`).

The guard: R1 asks the route only when the named namespace has two view
keys; R2 writes a reference plain iff the named namespace has one view
key `k` and `E(k)` is that namespace alone (Addendum 3). Under the empty
table or a table that maps no namespace of the chain, no namespace has
two view keys and no key is held by two namespace entities, so every
reference is `Ref::unit` of the own key, written exactly as before
WP-141: no digest moves. One exception fails closed: `E(k)` carries a
cause for the whole image when any namespace's view key cannot be formed
(a depth or a cycle, which no source reaches today), and then every R2
reference carries it where the empty table gives none (second review F4). The table of namespaces (`E(k)`, the inline sets, the
directives written in each) is made in one pass over the image before
the walk reads it, so nothing depends on the order units are written in.
`Ref::views` and `Ref::part` are never written for a pre-image.

Each owned using-directive and alias whose reading for a view key is
not whole is reported, informational only (`Output::namespace_parts`):
the unit, the key, whether it is the written reading, and the
namespaces of `E(k)` it misses with the file of each one's first
opening. An owned whole-namespace reference whose target is a dependency
namespace with no owned opening here, where a rule maps its owned view
to another key and the reference would be whole for that key, is
reported in `Output::namespace_openings` (WP-143 F3: tells the user to
add the empty owned opening). When `rule_use` is on, each owned
whole-namespace reference naming a namespace that holds a dependency
part and has an owned view mapped by rule `r` to a different key is
counted per rule in `Output::namespace_surplus` (WP-143 item 5; the
surplus, `verify.md` §8, §9.4). The display name of a using-directive
whose written reading is `Ref::part` says which part it names
(`verify.md` §2.1; the words are provisional).

Every site that writes a key (a unit's
own, a reference from another unit's stream, a parent, a
specialisation's template name) takes it through the one mapping, so an
entity and every reference to it agree (WP-110). With `R` empty none of
this is consulted.

Two different entities of one translation unit with the same mapped `KeyId`
are a **key collision**: every unit with that key is indeterminate (§10).
That holds of every entity the walk gives a key, not of units only: an
entity with no unit (a specialisation that is only named, a function that
only a block-scope `extern` declaration in a templated function declares,
§2.2) is still written into references by its key, so two entities the
rules give one key are a collision even if one of them, or neither, has a
unit; if no unit has the key, the order unit is marked, so that the
collision is a finding. Entities whose keys are equal under no rule are
one entity, not a collision (WP-103).
A part of a unit (a resolved or `default_argument` unit, `digest-kinds.md`
§11.1, §11.4) is keyed under its owner's key and follows its owner's key
cause: every part of an owner whose key collides is indeterminate with
it (`Collision`), whether or not another part shares its key, and parts
of two colliding owners that share a key are the owners' collision,
counted once (§12), whichever of them uses made the parts.
Declarations that the language lets a scope repeat and that Kiln does not
join into one entity (a using-declaration and its using-shadows, a
namespace alias, and every declaration keyed by content) are the same
entity when their keys and their digests are equal, and a collision when
only their keys are.
An operand unit of a repeatable declaration follows the same rule.
Equal operand digests under the same key coalesce. Different digests
under that key still collide. An owner's collision still marks every
one of its parts, even if the parts have equal digests.
The exception is namespaces: two namespaces that a rule gives one key (the
new namespace mapped onto the old one, which still exists for what stays in
it) are **merged**. Each is written as a unit with that key; if what the
two namespaces are is the same, those are one unit (§11), and if not,
verification finds two digests under one key.

## 4. Streams

A unit's digest is `H("slip.unit.v1", stream)`: the tagged digest of a byte
stream the walk produces. The stream is a sequence of **nodes** in the
encodings of `spec/model.md` §2.

```
Node := tag: uv, fields…
```

`digest-kinds.md` gives every node its tag (Slip's own numbering, never a
Kiln discriminant), its fields in order, and their encodings. A node's
encoding is self-delimiting given the tables: every list is preceded by its
count and every optional field by its presence byte, so two different trees
cannot produce the same bytes.

### 4.1 References

Wherever a node refers to an entity:

```
Ref := none = 0
     | unit = 1,  id: KeyId                       an entity with a key (mapped, §3.4)
     | local = 2, ordinal: uv                     a local object or alias of this unit (§4.3)
     | template_param = 3, depth: uv, index: uv
     | param = 4, level: uv, index: uv            a function parameter named inside a signature
     | outer = 5, owner: KeyId, index: uv         a local variable, parameter or binding of another unit (§4.3)
     | views = 6, count: uv, ids: KeyId*          a namespace named to find members under several view keys (§3.4), ascending
     | part = 7, id: KeyId, view: bool            a namespace named whole, not whole for its own key (§3.4)
```

A reference names the entity, never the declaration it was found through:
a using-declaration, an alias or an injected class name resolve to their
target.

### 4.2 Types and values

A type is written as its digest, `H("slip.type.v1", type stream)`, where
the type stream is the structure of the **canonical** type (Kiln's
`canonical`, plus the adjustments `digest-kinds.md` lists where Kiln's
canonical form keeps a spelling), with entities as `Ref`s and component
types as their digests. A constant value is written by the rules of §7. Both
are memoised per parse; the memo is not observable.

A dependent type or key can hold an expression (the operand of a
`decltype`, an array bound, a `noexcept` operand, a requires-clause). It
is written as an expression of §6 inside the stream that holds it.
Entities the expression itself declares (the parameters of a
requires-expression or of a lambda) are numbered from 0 within that
stream; a reference to a local entity declared outside it uses the
ordinal of the unit being written (§4.3), and a type digest that holds
such a reference is memoised for that unit only. In a `decltype` operand
a parenthesis that is the whole operand is written, since it changes the
type.

### 4.3 Local entities

A local entity has an **owner**: the innermost entity with a key whose
own stream holds its declaration. For what a function body declares
(in any block of it) the owner is the function; for what a lambda's
body declares, the call operator (for a generic lambda the call
operator template, and in an instantiated body the specialisation);
for a closure type outside a function body, the declaration whose text
holds the lambda-expression (the variable or field for an initialiser,
the function for a default argument, the template for a default
template argument). A member of a local class has an ordinary key and
is the owner of what its own body or initialiser declares.

- Parameters, local variables, structured bindings and labels are
  **local objects**. Inside the unit whose stream holds their
  declaration they are numbered in the order the walk first meets
  them, by declaration or by reference, in one sequence for the unit,
  and referred to by `Ref::local` with that **ordinal**. Their names
  are not digested. An entity referred to before its declaration is
  walked (a `goto` to a later label) gets its ordinal at the
  reference; its declaration writes that ordinal and then what it is.
- Local classes, enumerations and closure types are **local types**.
  A local type has a key: its parent is its owner and its name is
  `local(n)`, `n` counting the local types of that owner in the order
  the walk of the owner's stream meets their **declarations** (the
  declaration statement of a class or enumeration, or the statement an
  elaborated type specifier first declares it in, or the member function
  whose noexcept-specifier does, `digest-kinds.md` §6 "Placed classes"; the lambda-expression of a closure). A reference never numbers a local
  type: a function's own return type can name one before the body is
  walked. The members of a local type have ordinary keys under it.
- A local type is digested in place, at its declaration, in the stream
  of the unit that holds it, and is not a unit: its number, its own
  stream, then the streams of the members a class's member lists name
  (§5), in the order of those lists. A closure whose lambda-expression
  the walk meets again (Kiln copies a default argument it rewrites)
  writes its number alone.
- **A local type in an operand** (WP-611): a type that only an operand of
  its owner declares (a lambda in a written type, `decltype([] { … })`, or
  in a template argument) is a derived unit, keyed `local(n)` under the
  owner like any other. The owner's stream writes the type as a reference,
  and the operand unit writes its number alone; the unit holds what the
  type is, with its members in place. The operand unit alone would show a
  changed selection only where the lambda's text names a function, and not
  what a member defaulted in it selects. The numbering finds these
  types when it walks the owner's operands; a local type that the stream of
  such a unit declares is in that unit's place, as in a function's.
- What would be a derived unit were the type not local is a derived
  unit all the same: a specialisation of a generic lambda's call
  operator or conversion function, an implicit member defined on use, a
  member defaulted on its first declaration (WP-611). The last is a unit
  used or not, so that a reference to one of its parameters is
  `Ref::outer` whether or not anything uses the member; its body is in its
  `definition`, present once Kiln made it. The class's own stream writes
  its declaration in place, with no body, as before; that a use makes the
  body does not change the class's stream, but where the front end leaves
  the exception specification of a written `= default` to the use, the
  stream is indeterminate (`local/deferred-exception-spec`) until one makes
  it. The pattern's member in
  a template has no body and is no unit; each instantiation's member is one.
  Such a unit is keyed under the local type and is no part of the
  stream that holds the type, so a use never changes a declared unit
  (§1 rule 5). A specialisation is one whatever made Kiln instantiate it
  (§2.2 "Every instantiation has a unit"): a call, a conversion of the
  closure to a function pointer, an unevaluated operand (WP-158).
- An instantiated default argument of a local function that is no unit
  (a local class's member, the call operator of a lambda that is not
  generic, in an instantiated body) is a `default_argument` unit
  (`digest-kinds.md` §11.4), keyed `parameter(i)` under the function's
  key (the members of a local type have ordinary keys), derived, origin
  file the function's (WP-158). The function's own stream, written in
  place, writes the parameter's default as absent, as for every
  instantiated declaration; without the unit the expression would be in
  no stream.
- A local alias or typedef is written in place with its ordinal and
  aliased type. A reference to the alias itself that has no key because
  the entity is local writes `Ref::local` only for an ordinal already
  assigned in this unit. Otherwise it remains indeterminate. See
  [WP-540](landed/digest/WP-540.md) for operand and alignment references.

The walk order is fixed by `digest-kinds.md` (each node lists its children
in order), so numbering is a function of the program and not of the parse.

**Numbering an owner.** The number of a local type is needed wherever
its key is: at its declaration, at a reference that the walk meets
first, and in another unit (the return type of a function that returns
a closure; a call of a closure held by a namespace-scope variable; the
key of a derived unit under it). It is found by numbering the owner:
a walk of the owner's own stream that stops at each local type's
declaration without entering its members, records the local types and
the local objects the owner declares, in order, reads no key, no type
and no reference, and writes nothing. The walk goes on into the streams
of the owner's units that hold what its own stream leaves out, each
recording only what was not met before: the resolved unit `definition`
of an owner of the definition class (`digest-kinds.md` §11.9: the body
of an instantiated function, the initialiser of an instantiated
variable), whose parameters the own stream met first. Finally it walks
the instantiated `default_argument` units in parameter order, or the
one unit for an instantiated field (§11.4). Each part has a fresh
stream, including its operands. Each default starts checking its local
type numbers at the number of types already recorded for that owner.
The owner's key and that ordinal together identify the type. Two
specialisations can each have a first closure `local(0)` without
sharing a key. An unused default contributes no instantiated expression.

The owner of the variable of each expanded expansion statement is numbered
too: Kiln keeps the statement's pattern parts in an instantiated body,
so a specialisation's `definition` names its pattern's variable, by
`Ref::outer`. So is the owner of the variable a lifetime-extended
temporary extends, when that owner is a template's pattern or a member
of one: Kiln shares a non-dependent temporary of a pattern's body with
its instantiations (a range-`for` over a prvalue: the temporary's
`LetData` `extending` is the pattern's `__range` variable), so the
specialisation's `definition` names that variable by `Ref::outer` too
(WP-123). A non-dependent operand such as `decltype(V)` can likewise
keep a reference to the pattern's variable or structured binding. Before
sealing the numbering table, the walk reads Kiln's unevaluated
`DeclRefExpr` targets and numbers the template owners of those local
objects. A parameter of the function's own prototype already has its
index. A reference in a specialisation keeps the key of the declaration's
actual owner, including when the specialisation also declares a local
named `V`. The order units are written in cannot affect the numbers,
and each owner is numbered once. A
local type that the numbering of its owner does not find (a
lambda-expression that only a type holds, an owner that is a namespace
or a class) has no key: whatever needs it is indeterminate (§10).

**Local objects of another unit.** The body of a derived unit under a
local type names local objects that its own stream does not declare:
an instantiated body of a generic lambda refers to the variables of
the enclosing function its closure captures, and to those it only
names in an unevaluated operand or as constants. Such a reference is
`Ref::outer`: the key of the object's owner and the object's index
among the local objects that owner declares (the variables an
init-capture declares, in capture order; then the parameters, in
order; then the others in the order the numbering meets their
declarations). Inside the unit that holds the declaration the same
object is `Ref::local`. Neither form is allowed in a key, except
the `Ref::outer` of a key that reaches a local object
(`spec/landed/digest/WP-354.md`, "The form.").

**Lambda-expressions inside a key or a type.** A closure type whose
lambda-expression is walked inside a key or a type digest (the operand
of a `decltype` in a signature, a template argument) would need the
key that is being written. The key or type that holds it is
indeterminate. A content digest is a unit of its own, not inside the
key or the type digest that asks for it (the key of a `consteval`
block, which a closure under it reaches from a type): its
lambda-expressions are written as where it is asked for alone, so the
digest does not depend on what asked first (WP-208 fix round 3).

**Names a program reads.** A local entity has no key that a rule can
map, and no spelled-entity record can report it, so a rename of a
local type is invisible to the digest unless the stream writes the
name where the program reads it. The symbolic form of a value derived
from a name therefore includes the written names of the local types it
would print:

- A function name (`__func__`, `__FUNCTION__`, `__PRETTY_FUNCTION__`,
  and `__builtin_FUNCTION()` or `__builtin_source_location()`, a
  `SourceLocExpr` of the function-name kinds) lexically inside a member
  of a named local class, at any depth (through nested local classes
  and lambdas), writes the names of the named local types around it, up
  to the owner, outermost first. A unit under a local type (a generic
  lambda's specialisation) writes those around its entity; a stream
  that writes a local type in place, those it is inside.
- A `typeid` whose operand mentions a named local type (the type
  operand, or the static type of an expression operand, through
  pointers, references, arrays, member pointers, function types and
  template arguments) writes, after the operand, the names of those
  types with the named local types around each, in the order met.
- An unnamed local type or a closure has no written name: nothing is
  written for it. A rename that nothing reads stays equal.
- A reflection of a local entity can read its name (`identifier_of`): a
  reflected type writes the names of the named local types and block-scope
  aliases it mentions, another reflected local entity its own name after those
  of the named local types around it. A block-scope alias has no key, so where
  its reflection is a template argument, the specialization has none either and
  is indeterminate (`key/local`).
- A template instantiated with a local type prints it too (`f<X>` in a
  specialisation's `__PRETTY_FUNCTION__`); its instantiated body, the
  resolved unit `definition` since WP-045, is held to the same rule,
  which no pair test shows yet.

**An owner keyed by its content.** A `consteval` block is the call of
a lambda (P3289R1) that Kiln gives the block's scope as owner; its
closure is owned by the block, whose key is its own content digest
(§3.3). Inside that digest the key of the block is not yet known: the
local types under it have the parent `SELF_KEY`, which can only mean
the unit being digested, and nothing computed with it is memoised for
another unit.

**What these rules do not yet show.**

- "In an instantiated body the specialisation" holds since WP-045: the
  instantiated body is the resolved unit `definition`, which numbering
  the specialisation walks (the implicit constructor of a local class of
  a function template's specialisation, a closure an instantiated body
  passes to another template, a lambda in a variable template's
  initialiser, a lambda returned from a generic lambda's body:
  `tests/differ/_/inst-*`). A lambda in the default argument of an
  instantiated function is in that function's `default_argument` unit,
  which the numbering of that specialisation now walks (WP-475).
  A lambda in a default *template* argument for which no unit walks
  the instantiated expression still has no number.
- Kiln's owner of a lambda in the default argument of a lambda's
  parameter is the function whose body holds the outer lambda, not the
  call operator whose stream walks the default: the numbering of that
  function enters the call operator's parameters' default arguments
  (and nothing else of its members) so that it finds the closure.
- A local class's other members (`members-other`, digest-kinds §5.6)
  are written sorted by key, as a namespace-scope class's are: their
  order in the class is not semantic, and their keys under the local
  type are as stable as the type's number.

- A value computed once and used at several places (Kiln's opaque values)
  is numbered in the same way as a local object, in a sequence of its
  own: the first use writes the number and the expression, later uses
  the number.

**Back-references.** Kiln's AST is a graph in places: one statement or
expression node is the child of two parents, or is reached through the
semantic form and again through the form as written. In one stream the
statement and expression nodes are counted in the order they are first
written, in one sequence for both, from 0 at the head of the stream. A
node that the walk reaches again in the same stream and **in the same
state** is written as `backref` (`digest-kinds.md` §1.7): its tag and
`uv` the count of its first writing; its rows and children are not
written again. The state is every fact of the walk other than the node
that a row reads: whether an instantiation-dependent expression encloses
the node, and whether a key is being computed
(`spec/landed/digest-kinds/WP-049.md` "The state" lists the rows that
read each); a node reached in another state is written in full and
counted again. A first writing carries no number, so the stream of a
unit in which no node is reached twice is what it is without the rule.

- Opaque values come first: an `OpaqueValueExpr`, and a node numbered as
  an opaque value's source when the walk reaches it, are written by the
  rule above, are not counted, and are never written as `backref`.
- Nodes walked while a canonical operand is written (profile mode,
  `digest-kinds.md` §4.4) are not counted and never written as
  `backref`. A requires-expression inside a key is also written in
  profile mode (it numbers its own parameters), so its nodes are not
  counted either.
- A back-reference names a node of its own stream only. A type digest, a
  key, a discriminator, a content digest, a unit and each element of a
  `*sorted` list (encoded alone before the list is sorted) is a stream
  of its own, enclosing or enclosed: none names a node another wrote.

Why it cannot hide a difference: two streams are equal only if every
first writing is equal and every back-reference names the same count,
that is, the same node shared at the same places in the same state, so
the node means at its second place what its first writing says. Sharing
is a fact of the AST that Kiln builds deterministically from the
translation unit: a change that turns a shared node into two equal nodes,
or the reverse, changes the stream, a difference where the code
generated is the same (allowed, §1 rule 6), which the shapes the tests
hold do not show when only names change.

### 4.4 A stream does not depend on when it is written

**A unit's stream is a function of the translation unit and the unit
alone.** It does not depend on which units were written before it, on
whether a type digest, a key or a local numbering it uses was already
computed and memoised for another unit, or on whether it is written by
the ordinary walk or written again afterwards. Consequences the code
must keep:

- every numbering a stream uses (local entities §4.3, opaque values,
  back-references to a node already written in the same stream) starts
  from nothing at the head of the unit's stream, and is saved and
  restored around a stream written inside another (a type digest, a
  key); a back-reference, besides, never names a node of another
  stream (§4.3 "Back-references");
- a memo holds only values that are functions of their key (a type's
  digest, an entity's key), never a position in some unit's numbering;
- nothing a stream writes is read from state that writing another
  stream changed.

Two interfaces stand on this property and check it: `slip_digest::records`
computes a unit's key again after the walk and compares it with the one
the walk used (`spec/verify.md` §2.3), and `slip_digest::trace` writes a
unit's stream a second time and accepts it only if it hashes to the
unit's digest (`spec/verify.md` §6.1). A unit for which the second
writing differs is a defect of the walk; it is counted
(`verify.traces.unstable`, `spec/verify.md` §7.2) and loses its
place, never its finding. The tests of the two interfaces hold the
property over every pair test: every record's key is the walk's
(`tests/records.rs`), and every unit has a trace whose stream hashes to
its digest (`tests/trace.rs`).

## 5. Declarations

For each unit kind, `digest-kinds.md` lists the fields of the stream. The
rules common to all:

- **Order that is behaviour is kept**: base classes, non-static data
  members, virtual functions, enumerators, parameters, template parameters,
  the captures of a closure. **Order that is not is removed** by sorting by
  key: the other members of a class, the friends of a class, the members of
  a namespace (which are not listed at all: a namespace's unit holds only
  what the namespace itself is).
- A class's unit lists its members by key and holds the class-level facts
  (bases, layout-affecting attributes, `DefinitionBits`); each member is a
  unit of its own.
- A function's unit holds its declaration facts (type, specifiers,
  attributes, default arguments, contracts) and, if it is defined, its body.
  A function defined in one parse and only declared in the other has
  different digests.
- A template's unit holds its head and its pattern, digested as written,
  with dependent constructs by structure (§8).
- Access, linkage, storage class, `inline`, `constexpr`/`consteval`,
  `virtual`, `final`, deleted and defaulted, the module a declaration
  belongs to, and every attribute Kiln stores are included. Linkage is
  the linkage of the name, not only the storage class written: for an
  entity at namespace scope it, whether an unnamed namespace encloses it,
  and the visibility its enclosing namespace openings give each of its
  declarations are the row `enclosing` (`digest-kinds.md` §1.7); an
  entity in a class or a function takes them from that class or function,
  whose unit holds the row.

## 6. Statements and expressions

Every statement and expression kind has a row in `digest-kinds.md`. The
rules common to all:

- An expression node writes its kind's tag, its value category and object
  kind, its type (§4.2), then its kind's fields.
- **Implicit nodes are nodes.** Implicit conversions (with their cast kind
  and base path), materialised temporaries, bound temporaries, cleanups,
  implicit `this`, default arguments and default member initialisers at
  their point of use, and constant-expression wrappers (with their value)
  are all written. Only a redundant parenthesis is skipped: one around an
  operand that is not instantiation-dependent, outside a canonical operand
  (`digest-kinds.md` §7 "Parentheses"); in a dependent operand a
  parenthesis can change the meaning (`decltype((x))`, `&(T::m)`).
- **The selected entity is written wherever one was selected**: the callee
  of every call, the constructor of every construction, the conversion
  function of every user-defined conversion, the allocation and
  deallocation functions of `new` and `delete`, the `begin`/`end`/`get`
  functions a range-for or structured binding uses, the functions a
  coroutine or a rewritten comparison uses, the destructor a temporary or a
  `delete` runs.
- A call's "found by argument-dependent lookup" bit and "had several
  candidates" bit are not written when the call is resolved: the callee is
  the fact. The same holds for a construction and for a resolved name. A
  qualified member call's suppression of virtual dispatch is written.
- Of a resolved name, the qualifier, the declaration it was found through
  and its template arguments as written are not written (§1 rule 2,
  §4.1). The template arguments are written when the entity named is a
  template, where they are part of what the name means.
- A use of a default argument writes which parameter's it is, by
  position, and not the expression: that is in the unit of the function
  (or, in an instantiation, in the default argument's own unit, §2.2).
- Stored results are written: the value of a type trait, of `noexcept(e)`,
  of a concept check or a requires-expression, of `sizeof...`, of
  `offsetof`.
- Values the front end does not store (`sizeof`, `alignof`, the condition
  of a `static_assert`) are covered by their operands: they are functions
  of types and expressions whose digests are compared, in a translation
  unit all of whose units are compared.

## 7. Constant values

A constant is written by structure, never by Kiln's interned id:

- integers and booleans by type and value; floating-point values by format
  and exact bits; null pointers by kind;
- a pointer by its base (an entity as a `Ref`; a string literal by its
  kind, type and bytes; a label by its ordinal; a lifetime-extended
  temporary by the `Ref` of the declaration that extends it and the
  temporary's index among that declaration's, since a temporary can hold
  a pointer to itself and its value is written where it is materialised;
  `typeid` by the type; another constant of Kiln's store by its content,
  `H("slip.value.v1", stream)` of the stream that writing that constant
  here would give, computed apart from the unit as a key is), its offset
  and designated type;
- a pointer to member by the member's `Ref` and its path;
- an aggregate by its type and its target-layout image with padding bytes
  zeroed, the ranges of the image that hold no value (padding and
  uninitialised subobjects: not a function of the type alone), each
  relocation written as the pointer it holds, and each active union
  member as a `Ref`.

String literals are compared by content: whether two literals are the same
object is unspecified by the language and is not digested.

## 8. Templates and instantiations

- A template's pattern is digested with dependent names by structure: a
  dependent name's identifier and nested-name structure; for an unresolved
  call, the set of declarations found at the definition (as sorted `Ref`s)
  and whether the name is subject to argument-dependent lookup at
  instantiation. Its explicit template arguments are written too, and an
  expression among them that no template was chosen to convert it for
  (`get<n::k>(t)`) is the pattern's own expression, walked in full as
  every other (§6; `digest-kinds.md` §4.6 `ArgView` `Expr`, WP-123), so
  what it names is compared under the rules.
- Template parameters are `Ref::template_param`; their names are not
  digested.
- Each specialisation that exists in the translation unit is a unit: an
  explicit one is declared, an implicit one is derived (§2.2). Its digest is
  that of the instantiated declaration, exactly as for a non-template.
  Dependent lookups resolve at instantiation, so this is where a change in
  what an unqualified call inside a template finds becomes visible.
- **A specialisation whose substitution failed** (WP-136, Kiln WP-3281).
  Kiln keeps some failed candidates as `DeclFlags::INVALID` declarations
  and marks them in `DeclArena::subst_failed(d)` with a `SubstFailedKind`
  when every error forming them was trapped (a SFINAE context or a
  discarded diagnostic capture) and printed no error. The walk treats each
  kind as follows:

  | Kind | `SubstFailedKind` | In the digest |
  |---|---|---|
  | 1 | `FunctionSignature` (deduction, explicit arguments, a guide) | no entity: no unit (§2.1), nothing lists it, nothing of it is read |
  | 2 | `ExplicitSpecifier` (`explicit(expr)` failed) | no entity: no unit |
  | 3 | `VariablePartialAmbiguity` | no entity: no unit |
  | 4 | `ClassPartialAmbiguity` | a nameable incomplete type (`X<int>*`), never complete: written exactly as a specialisation that was never instantiated (not a unit when `Undeclared`, and determinate when named); if a later explicit specialisation gives that same declaration a definition, members or bases while `ClassPartialAmbiguity` remains set, it fails closed with `Unaccounted("decl/class-partial-ambiguity")` |
  | 5 | `LocalOfFailedSignature` (and any valid closure or local owned by a kind 1 or 2 specialisation) | part of a declaration that is no entity: never reached |
  | 6 | `OtherTrapped` | indeterminate, `Unaccounted("decl/trapped")` |
  | unmarked | `None` on an `INVALID` declaration | a real error: indeterminate, `Cause::Error` (§10) |

  Any `Ref` that reaches a declaration of kind 1, 2, 3 or 5 (or owned by
  one through `closure_owner` / `ctx`) makes the referring unit
  indeterminate with `Unaccounted("ref/failed-substitution")` and does not
  queue the target. If the `closure_owner` / `ctx` walk exceeds its
  256-step bound (on a unit whose `subst_failed` table is non-empty), the
  walk fails closed with `Unaccounted("decl/subst-failed-depth")` rather
  than silently dropping or accepting the declaration.
- A specialisation records the template or partial specialisation it was
  instantiated from, as a `Ref`.
- The guarantee for templates rests on the instantiations. A pattern's
  digest holds what Kiln's AST holds for the pattern, and some of what
  decides an instantiation is not there (`digest-kinds.md`, "Hazards
  accepted for now"): a transformation whose only effect is on such a
  fact is found in every specialisation the translation unit
  instantiates, and in no other.

### 8.1 Relaxed pair digest (`stream'`, `list'`, `RelaxedUnit`)

When a walk is given `Relax` (only in the verify job's step-1 post-image walk
and step-4 pre-image walk when the declaration contains a namespace rule, and
in tests; never in the map phase, `slip parse`, `records`, or `query`), it
computes a second, relaxed digest alongside the strict unit digest without
changing a single byte of any strict digest, key, names digest, memo, counter
(other than non-zero `digest.relax.*`), or cause (WP-187).

**Recording inputs and fail-closed causes.** With `Relax`, both step-1 and
step-4 parses enable Kiln's written-reference table (with pattern nodes and
per-specialisation rows) and preprocessing record (`PpRecord`). Each missing
input fails closed with a named cause and increments `digest.relax.no_tables`:

| Cause | Absent input | Effect |
|---|---|---|
| `relax/no-written-refs` | written-reference table off or has `unrecorded` sources | no set site admitted (every set candidate gets byte `0`) |
| `relax/no-pattern-nodes` | pattern-node table absent | no set site admitted |
| `relax/no-spec-rows` | per-specialisation row table absent | no set site admitted |
| `relax/no-pp-record` | preprocessing record absent | no string site admitted (every string candidate gets byte `0`) |

**Candidates.** A **candidate** is a position in a unit's stream or fact list
fixed by node kind alone:

- **(S) Set candidates**:
  1. `UnresolvedLookupExpr.b` (the found-set `ref*sorted` payload);
  2. `TemplateTables.oper_lookups` (`by_expr` `ref*sorted` payload immediately
     after its `opt` presence byte);
  3. `Fact::Found` and `Fact::Oper` entries in the unit's own fact list
     (`digest-kinds.md` §4.4 rule 6).
- **(L) String candidates**:
  4. `StringLiteral` (the contiguous strict payload `ty`, `StringKind` tag,
     and `string` value; §9).
- **(R) Statement candidates** (WP-876):
  5. `TemplateTables.oper_lookups` of a `CXXForRangeStmt` (`by_stmt`
     `ref*sorted` payload immediately after its `opt` presence byte): what
     ordinary lookup of `!=`, `++` and `*` finds at the definition.
- **(M) Member lists**:
  6. the list of the other members at the end of a class's member rows, sorted by
     key and without duplicates, of every class that is not local (WP-877).

A candidate counts **only** when its bytes go directly into the unit's own
stream hashed by `finish(UNIT_TAG)` (full walk, `in_key == 0`,
`type_nesting == 0`, `spelling_off == 0`, no active profile frame, not
numbering, `dropped == 0`, not detached, not probing, matching stream identity)
or it is a `Found` or `Oper` entry of the unit's own fact list. Nested streams
(type digests, keys, discriminators, constant digests, profile frames,
candidate streams, sorted sub-streams) never emit site bytes.

**`stream'`, `list'`, and `RelaxedUnit`.** `stream'` is the unit's strict
stream before the fact list, and `list'` is the unit's fact list, with **one
site byte immediately before every candidate's payload**:

- `0`: not a site; the strict payload follows unchanged;
- `1`: a set site (valid only at `(S)` candidates); nothing follows;
- `2`: a string site (valid only at `(L)` candidates); the marked content
  follows (`tag StringKind`, element `type` digest without array bound,
  `uv count`, then `count` parts each `uv 0, bytes` for an unmarked stretch or
  `uv 1, bytes` for a marked run);
- `3`: a member list with member sites (valid only at an `(M)` candidate; WP-877);
  the keys of the members that are no site follow, then the sites (`uv count`, the
  keys as the strict list has them; `uv count`, a digest for each site, ascending).
- `4`: a statement site (valid only at `(R)` candidates); nothing follows.

**Member sites (WP-877).** A `static_assert` has its content for a key, so a set in
its condition changes its key, and the list of its class. A **member site** is a
`static_assert` in the list that has a `RelaxedUnit`. Its `relaxed` digest stands in
the list in place of its key; its `payload` is the key. Assertions of one class
with one `relaxed` digest are no sites and stay among the keys: which of them is
which in another image cannot be said. A list without a site gets byte `0`. The
strict list does not change. The relaxed digest of a class is computed after those
of its assertions, and a class without one of the two kinds of site has no
`RelaxedUnit`, as any unit.

`list'` is written when the strict fact list is due **or** at least one
`Found`/`Oper` entry is a site; otherwise `list'` is empty.

```
lp(x)      = uv(len(x)), x
relaxed(U) = H("slip.relaxed.v1",       lp(stream') ‖ lp(list') ‖ lp(sel))
frame(U)   = H("slip.relaxed.frame.v1", lp(stream') ‖ lp(list'))
payload    = H("slip.relaxed.payload.v1", strict_payload_bytes)
```

`sel` encodes the selection rows of the set sites and the statement sites: `uv
site_count` of both, then per such site in order `uv row_count` followed by `row_count` sorted, deduplicated
length-prefixed rows. A determinate unit (`cause == None`, after collisions
and taints) with at least one site produces a `RelaxedUnit { class, key,
digest, relaxed, frame, sites }` (sites in `stream'` order, then `list'`
order), returned for the groups the walk gives detail for.

#### G-pat set sites and the operator join (WP-189)

In production (`Relax::production` for step 1 post-image, `Relax::for_pre` for
step 4 pre-image carrying step 1's used-namespace-rule `RelaxScope`), G-pat set
sites are enabled when the declaration contains a namespace rule and that rule
is used (`rule_use` non-zero) in the observer; when no namespace rule is used,
no `RelaxedUnit` is emitted.

- **Stage 1 — the join (`PatternNode::Expr` and `PatternNode::Oper`).**
  - For `UnresolvedLookupExpr.b` and `Fact::Found`: not a site unless `aux & 1 != 0`
    (ADL enabled), `expr_nns` is absent (unqualified), and no element of the set
    is a `TemplateTemplateParm`. Joins to `PatternNode::Expr(expr)`.
    The callee of a call written with the path of a namespace is a site too, although its
    set is closed (below, "The form of a callee").
  - For `TemplateTables.oper_lookups` and `Fact::Oper`: joins to
    `PatternNode::Oper(expr, 0)` (and `PatternNode::Oper(expr, 1)` for a binary
    `CXXFoldExpr`; Kiln `spec/ast.md` §18.13.7).
  - Every joined entry must carry `REF_DEPENDENT`, have no `entity`, and have a
    `found_at_definition` set with `FOUND_ADL` whose canonicalized declaration
    set (`ast.first(ast.strip_shadow(d))`) equals the walk's set. A candidate
    failing the join or entry-set check stays strict (byte `0`) and increments
    `digest.relax.sites.not_admitted`.
- **The form of a callee (WP-973).** The callee of a dependent call can take its function from
  a set found at the definition in two forms. **Bare**, it is an `UnresolvedLookupExpr` with
  `aux & 1` and no qualifier, and what the arguments find is added at the instantiation. With a
  **path**, it has a qualifier that names a namespace or the global one and not `aux & 1`, and
  nothing is added. A set site at the callee of a `CallExpr` in the unit's own stream leaves out
  what the strict stream has of the form, whichever of the two it is: the bits
  of the call's flags but the first (`digest-kinds.md` §7; the ABI's spelling and the open lookup
  follow from the form), the bit `aux & 1`, and the qualifier with its presence. A byte
  that the strict stream does not have there stands for each: 8 or 9 for the flags, 2 for the others.
  - The set of a callee with a path joins as an open one, but its `found_at_definition` has to be
    without `FOUND_ADL`.
  - The site has the form in memory (`RelaxedSite::call`): whether it is a path, and
    `H("slip.relaxed.call.v1", bytes of each part)`. The set is the site's `payload` as for any
    other. So nothing that is left out is lost: step 2r compares both (`verify.md` §4). In a
    unit with such a site `frame` is `H("slip.relaxed.call.v1", frame ‖ each form)`.
  - **A plain name (WP-1038)** has no template arguments. With a path, a function that is the only
    one of its name is no set for the front end: the callee is a `DeclRefExpr` to it. So of a plain
    callee `stream'` has the name and the site's byte alone, in one form for each node, with the
    byte 2 before the name and behind the site, and all else is in the site's form. The set of a
    `DeclRefExpr` with a path to a namespace, whose function is no template, no member and no
    specialization, is that function; its element has the class of an unrelated declaration. The
    selections of the instantiations are in `sel` as for any other set, and in the form too, as
    `picks`: `rows`,
    `H("slip.relaxed.call.v1", selection rows)`, and `sole`, whether the set is one such function
    and each row selects it. A `DeclRefExpr` has no rows and is `sole`. Beside `relaxed` the unit has
    `open` in memory: the same digest with no row in `sel` for its plain callees. It is `relaxed` in
    a unit without one. The list of a class has the `relaxed` of each assertion in `relaxed`, in the
    order of their `open`, and has the `open` in `open`. `verify.md` §4 says which of the two a pair
    compares.
  - Any other form is no site: a name in parentheses, whose lookup is closed without a path, a
    member of a class, a member call, an operator. `Fact::Found` has no form.
- **S6 exclusions (KG3).** No set site is admitted inside a lambda's
  `requires`-clause (template head or trailing) or inside an unevaluated
  operand (`sizeof`/`alignof` expression, `noexcept`, `typeid(expr)`,
  `requires`-expression, `decltype`, `typeof(expr)`) in a generic lambda's body.
  Candidates there stay strict and increment `digest.relax.sites.not_admitted`.
- **No set where no operator can be selected (Kiln pin `fba458ceb`).** Kiln
  records no `oper_lookups` entry for an operator expression none of whose
  operands can select a user-defined operator (`[over.match.oper]/1`: every
  operand of a non-dependent, non-class, non-enumeration type, such as
  `T* != T*`, `T* += n` or a fold over `bool`), and none for a `&&` / `||` on
  the constraint normalization spine of a `requires`-clause or a `concept`
  definition, parenthesised or not, including a nested requirement and a
  lambda's `requires`-clause (`[temp.constr.op]`; Kiln `spec/ast.md` §8.5).
  Such an expression is not a candidate: it has no set site and stays in the
  strict digest, where it is equal when the operands are. WP-189's two
  interims for these shapes (Option 2 `non_overloadable` and Option A
  `constraint_spine`) were retired at that pin (`docs/wp/WP-189.md`, "Retired
  at pin fba458ceb"): a candidate with no `PatternNode::Oper` is refused
  (`not_admitted`).
  - **`co_await` and `co_yield` (PR #61 fix round 2, WC1; gate removed by
    WP-218 fix round 1).** The argument of `operator co_await` is
    `promise.await_transform(e)` or `promise.yield_value(e)`
    (`[expr.await]/3.2-3.3`), a class whatever `e` is. Kiln at
    `fba458ceb` dropped the set when the written operand could not
    overload, and Slip made such a pattern indeterminate
    (`kiln/coawait-no-oper-set`, ledger row 1). Since Kiln WP-3805 (the pin
    `76435783a`) the set is recorded for every pattern `co_await` and
    `co_yield`, so they are read like any other set
    (`tests/gpat.rs` `wc1_coawait_and_coyield_have_a_set_and_change`,
    `equal/_/wp218-row1-coawait-shapes`), and the cause is gone.
  - **Except a fold over `->*` (PR #61 fix round 3, WD1).** Kiln's gate
    asks whether a fold's written operands (the pattern, the init) can
    overload, but a fold's later `->*` takes an intermediate result as an
    argument: built-in `p->*m` is an lvalue of the member's type, which
    can be a class or an enumeration whatever the written operands are
    (`(p ->* ... ->* m)` with `T* p` and `X T::*... m`, where `p->*m1` is
    a class `D` and the next `->*` calls a user `operator->*(D&, int C::*)`).
    Kiln at `fba458ceb` drops that set (and still does at `76435783a`:
    Kiln WP-3842, WP-218), and its instantiation then looks
    the operator up at the point of instantiation. So a pattern's
    `CXXFoldExpr` whose operator is `->*`, with no `oper_lookups` entry, is
    **indeterminate**, `kiln/fold-arrow-star-no-oper-set`, in the full
    walk and in a profile, never equal in the strict digest; it is decided
    from Kiln's fold node and its operator field. No other fold-operator
    makes a class or an enumeration from operands of neither: comma gives
    the right operand's type, an assignment the left's, `.*` is not
    overloadable, and the rest give arithmetic, pointer or `bool` results
    (`<=>` is no fold-operator). This is a workaround while Kiln is frozen
    (`docs/requests/kiln-workarounds.md` row 2): once Kiln records the set
    for every pattern fold over `->*`, it is removed and such pairs differ
    (`Changed`) through their sets. A fold over `->*` whose intermediates
    are all pointers, or that is instantiated with one element, is refused
    too (the pattern alone cannot tell).
- **`sel`, `rows`, `scoped`, and `hider`.**
  - For each `SpecRef` row of a joined pattern site's `(slot, entry)` pairs
    (`slot = 0` for `PatternNode::Expr` and `PatternNode::Oper(_, 0)`, `slot = 1`
    for `PatternNode::Oper(_, 1)` of a binary fold; SF3), `sel` writes
    `ref(spec)`, `uv slot`, `kind` (`1` + `ref(strip_shadow(entity))` when
    `entity` is present; `2` when `SPEC_BUILTIN`; `3` otherwise), and `flags`
    (`bit 0 = REF_REWRITTEN`, `bit 1 = REF_REVERSED`), never `how` or
    `found_at_definition`. Rows are sorted and deduplicated; `rows` counts
    distinct rows of kind `1` or `2`.
  - `scoped` per element of `elems` (MF1; WP-189 FR2). The site's **context
    moved** when the outermost entity enclosing the site below a namespace (a
    template or a class, its specialisations mapped to their template; a
    local entity, such as the closure type of a namespace-scope lambda, by its
    owner, the variable or function whose stream numbers it, §4.3; WP-189
    FR4), or the innermost enclosing namespace when there is none, has a
    mapped key in `RelaxScope::moved_keys`; a site whose context the walk
    cannot key, or a local entity without an owner, has not moved (fail
    closed).
    - In the post-image (step 1): for a member of a destination (`matched`)
      namespace of a used namespace rule (or nested in one), `4` when the
      site's context did not move; when it moved, `2` for a **mover** (its
      mapped key is in `RelaxScope::moved_keys`) and `5` for any other
      destination member (an existing one, WA2; WP-189 FR4); `3` for a member of a source-only
      (`produced`) namespace (it does not move); `1` for a member of an
      enclosing namespace (including the global namespace); `0` otherwise.
    - In the pre-image (step 4): for a member of a source (`produced`)
      namespace of a used namespace rule (or nested in one) that is owned (not
      read-only) in pre **and** actually moved into a destination namespace in
      post (`RelaxScope::moved_keys`: the mapped keys of the post-image's
      destination members that are owned, not `existing`, with a key and
      no cause, and not remaining unmoved in a source namespace in post; a
      mover is told by ownership and mapping, not by its key changing, so an
      entity with C language linkage, whose key the rule leaves as it is
      (`digest-kinds.md` §5.2), is a mover too, WP-189 FR5), `2` when the
      site's context moved and `4` otherwise (a stayer that loses a mover,
      WA-S); any other member of a source namespace (read-only dependency
      member OR owned-but-pinned/unmoved), and a destination member present
      in pre, gets `3`. Outside target namespaces, `1` for an enclosing
      namespace (including the global namespace) and `0` otherwise.
    - **The C-linkage split rule** (WP-189 FR5), in either image and
      before the rules above: an element is `0` when it is an entity with
      C language linkage (`c_linkage`, §3) and
      - its declarations lie in more than one namespace (the global
        namespace counts as one), or
      - it is not owned, yet has a declaration whose expansion location is
        in a file that is not read-only by its own path, or
      - its redeclaration chain is longer than the redeclaration limit
        (production: `REDECL_LIMIT`; a test lowers it with
        `Relax::with_c_linkage_redecl_limit`,
        `gpat::fr6_c_linkage_split_redecl_limit_refuses`, WP-189 FR6).

      Such an entity is one entity whatever namespace declares it, and a
      member of every namespace one of its declarations is in. Its key
      does not change under the rule, so neither its first declaration's
      namespace nor its key tells whether the edit moved it, and a class
      read from either can pass a change that binds an instantiation
      outside the run differently. Fail closed.

      The shapes, each a template `g` calling `f(t)` in the moved
      namespace, with `::f(long)` and `adl::f(S)` in a read-only header,
      the run calling `g(adl::S{})`. Each was accepted before the rule; the
      binding of `g(1)` outside the run (clang++ 19, `-std=c++20`) is
      given before and after the edit:
      - `c-redecl-ro-global`: a read-only global C definition `f(int)`,
        and an owned redeclaration moved in front of the template. `g(1)`
        is 2 before, 1 after.
      - `c-redecl-owned-global`: the same, with the global definition
        owned. 2 before, 1 after.
      - `c-redecl-ro-dest`: a read-only declaration in the destination,
        and the owned definition moved. 2 before, 1 after.
      - `c-hider-ro-global-mv` and `c-hider-owned-global-mv`: a global C
        definition first, `NS::f(double)` in front of the template, and an
        owned redeclaration moved in front. 4 before, 1 after.
      - `y4-collide-c`: an owned redeclaration left in the source
        namespace next to the moved definition. 2 before, 1 after.

      Tests: `gpat::fr5_c_linkage_split_never_passes`. An owned C-linkage
      entity with all its declarations in the one moved namespace is not
      split, and is a mover like any other (`2`).
    - Condition 2 (`spec/verify.md` §4 step 2r) passes `5` when gained (in
      the post-image only); `2`, lost or gained, only under the main-file
      exemption (WP-189 FR3, FR4); `1` only with `hider` in the lacking
      image, `clear` in the image that has it (WP-189 FR5), and none of the
      lacking image's `hider_refs` in the set of the image that has it
      (WP-189 FR6); `3` only when lost, under the main-file exemption; never `0` or
      `4`.
  - `main` (WP-189 FR2 MF3, FR3): `true` when the site's expansion location is in
    the observer's main file's own buffer range (`SourceManager::include_loc`
    invalid, and the buffer is the parse's main file), so not in an inclusion
    of any file, a re-inclusion of the main file included; `false` when the
    walk has no main file or cannot place the location. The walk is given the
    main file only when no other translation unit can include or import it
    (`slip_kiln::Unit::private_main_file`, WP-189 FR4: Kiln's driver options,
    the main unit's module declaration, and the extension of the main path as
    given and of its real path; `spec/verify.md` §4 step 2r), so `main` is
    `false` at every site of any other unit.
  - `hider` is `true` iff some used namespace rule's namespace on the site's
    lexical chain (stopping at the first scope that declares a visible
    non-hidden-friend declaration of the site's name before the site in TU
    order) declares the site's name before the site. Any `using namespace`
    directive (other than Kiln's compiler-synthesized implicit directive for an
    unnamed namespace, whose own explicit usings propagate to its parent) on
    the traversed lexical chain before the site fails closed (`hider = false`).
  - `clear` (WP-189 FR5, WA-fr5-u) is `true` iff ordinary lookup from the
    site reaches the global namespace with nothing on the site's lexical
    chain to stop or widen it. The chain is walked from the site up to the
    global namespace, which is not checked, by the same walk as `hider`.
    `clear` is `false` when any scope on the chain has, before the site:
    - a using-directive;
    - a using-declaration of the site's name, including one in an inline or
      unnamed namespace of that scope; or
    - a used rule's namespace that declares the name, which is a hider.

    It is also `false` when the site's chain cannot be named. A hider in
    the image that lacks an enclosing namespace's member (`1`) explains the
    difference only when the image that has the member reached it plainly,
    which is what `clear` says. A using-declaration that the edit moves in
    front of the template, past a hider that both images keep, gains the
    enclosing members in the post-image (`wa-u-cxx`, `wa-u-c`). Moved behind
    the template, it loses them (`wa-u-lost`). In both, the image that has
    the members is not `clear`, so the members are refused in a header and
    in the main file. Clang shows `g(1)` outside the run binding 4 before
    and 1 after, and 1 and 4 for the loss (`gpat::fr5_scoped_1_passes_only_by_the_hider_alone`).
  - `hider_refs` (WP-189 FR6, re-check e WE1), with `hider`: the reference
    bytes of every member of the hiding namespace (its redeclarations and
    inline namespaces included) named as the site is, other than a
    using-shadow or a declaration that is only an undeclared friend, in
    either order with the site, ascending; empty without `hider`. A hider
    whose members cannot all be written as references, or that has none,
    is no hider (fail closed). Like `clear`, it is kept in memory and in no
    shard section. **The hider-alone rule:** a differing `1` element passes
    only when none of the lacking image's `hider_refs` is in the set of the
    image that has it. `clear` reads only the lexical chain; the image that
    has the element may still reach the hider by another path, and then the
    hider did not alone make the difference. Clang (`g(1)` outside the run,
    before and after):
    - a read-only `legacy::f(double)` with a global `using namespace
      legacy;` or `using legacy::f;`: the post-image is `clear`, gains
      `::f(int)` and `::f(long)`, and keeps the hider in its set. 4, 1.
      The same through a transitive directive, an inline namespace (nested
      or not), a namespace alias, the owned header's own directive kept or
      added by the edit, or a C-linkage hider declared also in the global
      namespace or in one a global directive nominates;
    - a read-only `acme::f(double)` with a global `using namespace acme;`
      (the pre-image reaches the hider): 1, 4.
    - the other image reaching only part of the hider (WP-189 FR7,
      re-check f SF-F1): a member of an inline namespace `v1` that a global
      `using namespace NS::v1;` nominates, a member a later reopening adds,
      or the overloads a global using-declaration written between two
      reopenings sees; the other members are functions or function
      templates (with an explicit specialisation, which is no member of its
      own). `hider_refs` holds every member, of every kind, so one held
      member is enough: 1, 4 (or 8) and 4 (or 8), 1.

    Each is refused in a header and in the main file. Without a global
    path the hider is a differing element itself and passes only by its
    own class: a lost read-only source hider (`3`) only under the
    main-file exemption, a gained existing destination hider (`5`)
    anywhere (§8's limit). ADL does not count here, since the
    definition-context set holds no ADL result: a hider the post-image
    reaches only by ADL at the run's instantiation is lost (`3`). Tests:
    `gpat::fr6_hider_reached_off_chain_never_passes`,
    `gpat::fr7_hider_reached_in_part_never_passes`,
    `verify_job::wp189_fr6_global_using_keeps_the_hider_e2e`,
    `relaxed::step_2r_fr6_hider_in_the_having_set_refuses`.
- **The statement site (WP-876).** The operators of a dependent range-for have no
  written name, so no `PatternNode` joins their list. The front end has the
  selections in its token-less rows instead (Kiln `spec/ast.md` §18.15), whose
  cause is the root pattern of the statement.
  - *Admission.* The list is a site when a namespace rule is used and all of these
    hold. Otherwise it stays strict, and one of the counters
    `digest.relax.sites.stmt_not_admitted.<why>` says why:
    - S6 above does not exclude the position (`excluded`);
    - the statement is a root pattern or `stmt_pattern_origin` leads from it to
      one, a `CXXForRangeStmt` (`origin`);
    - the list that the walk wrote is the one the front end has for the statement,
      and for its root (`list`);
    - `stmt_oper_routes_complete`: the pattern and each specialization with a row
      have all five roles, each with whole routes (`rows`);
    - each element and each row can be written as references (`reference`).
  - *`sel`.* One row for each selection of an instantiation: `ref(spec)`, `uv slot`
    (`0` `begin`, `1` `end`, `2` `!=`, `3` `++`, `4` `*`), `kind` and entity as
    above (`2` when `how` is `Builtin`), `uv how` (Kiln's `RefLookup`), and
    `flags`. Sorted and deduplicated. The pattern's own rows are of no
    instantiation and are left out.
  - *No class.* `keep`, `hider`, `clear` and `main` are `false`, and `scoped` is
    `0` for each element. A list that differs never passes step 2r
    (`spec/verify.md` §4).
  - *What is not in the list.* `begin` and `end` are found by a member lookup or by
    ADL alone, when the template is instantiated. The definition finds nothing, so
    no stream has a list of them. Slots 0 and 1 are all that says what was
    selected. The tree digest writes the list as before.
- **Strict-walk invariance.** Set-site joins during the walk are strictly
  read-only; `sel`, `scoped`, `hider`, `stream'`, `list'`, `frame`, and
  `relaxed` are finalized only after all strict outputs (`digests`, `counters`,
  `causes`, `names`, `rule_use`, `made`, `fixed`, `existing_use`,
  `owned_lists`) are frozen.

**Proof that the relaxed encoding is one-to-one (node kind by node kind).**
We show that equal `relaxed(U)` digests imply (up to BLAKE3 collision
resistance) identical digested trees outside the sites, with sites at the exact
same candidates and of the exact same kinds, and equal `sel`:

1. **Top-level framing (`relaxed` and `frame`).** Every part of `relaxed(U)`
   (`stream'`, `list'`, `sel`) and `frame(U)` (`stream'`, `list'`) is
   individually length-prefixed with `uv(len)`. Moving bytes across a boundary
   between `stream'`, `list'`, and `sel` changes the encoded lengths, so equal
   `relaxed(U)` implies byte-equal `stream'`, byte-equal `list'`, and
   byte-equal `sel`.
2. **Strict prefix-free base.** Every wire primitive (`uv`, `sv`, `bool`,
   `bytes`, `digest`, `count`, `opt`, `tag`, `flags`, `name`, `ref`) is
   self-delimiting (`model.md` §2, `digest-kinds.md` §1.3). Every declaration
   (`DeclKind`), statement (`StmtKind`), expression (`ExprKind`), attribute,
   and table row is emitted in fixed table order. Back-references emit
   `tag BACKREF, uv count` (`walk_row::BACKREF`, disjoint from every `ExprKind`
   and `StmtKind` tag) and stop immediately, so a back-referenced node never
   introduces a candidate.
3. **Every non-candidate node kind.** For every `DeclKind`, every `StmtKind`,
   and every `ExprKind` other than `UnresolvedLookupExpr` and `StringLiteral`
   (including `PredefinedExpr`, `DeclRefExpr`, `MemberExpr`, casts, operators,
   literals, calls, dependent names, and lambdas), the node's own rows in
   `stream'` are byte-for-byte identical to the strict stream and are uniquely
   decoded in fixed table order. Every child expression or statement is
   recursively decoded in the same deterministic order.
4. **`UnresolvedLookupExpr` (candidate S1).** After `tag UnresolvedLookupExpr`,
   the strict common rows (`value_category`, `object_kind`, `deps`, `ty`),
   `aux` (`bool` ADL), and `a` (`name`), the decoder deterministically reads
   one site byte `b`:
   - `b == 0`: decodes strict `ref*sorted` (`uv count`, then `count`
     self-delimiting `ref` values);
   - `b == 1`: decodes zero payload bytes.
   No other byte is emitted. Because the site byte is **always** present, a
   strict set's leading `count` (`0` or `1`) can never be read as a site byte.
   `ColdExprData` and `templ::expr_maps` follow deterministically.
5. **Expression `TemplateTables.oper_lookups` (candidate S2).** At the end of
   every non-back-referenced expression, `templ::expr_maps` writes `expr_targs`
   (`opt` + args), `expr_nns` (`opt` + nns), then `oper_lookups` presence bit
   `p: bool`:
   - `p == false`: no candidate follows; `size_of_pack_origin` begins at once.
   - `p == true`: the decoder deterministically reads one site byte `b`: `0`
     followed by strict `ref*sorted`, or `1` followed by zero payload bytes;
     then `size_of_pack_origin` and remaining `expr_maps` rows follow.
6. **`StringLiteral` (candidate L1).** After `tag StringLiteral` and the prefix
   common rows (`value_category`, `object_kind`, `deps`), the decoder
   deterministically reads one site byte `b`:
   - `b == 0`: decodes the strict literal payload: `ty` (32-byte type digest),
     `aux` (`tag StringKind`), `a` (`string` = length-prefixed `bytes` +
     `tag StringEncoding`);
   - `b == 2`: decodes the self-delimiting marked content: `tag StringKind`,
     element `type` (32-byte digest), `uv count`, then `count` parts each
     `uv 0, bytes` or `uv 1, bytes`.
   Then `ColdExprData` and `templ::expr_maps` follow deterministically.
   **`CXXForRangeStmt` (candidate R).** Its row ends with the presence bit of
   the list. When it is `true`, one site byte follows: `0` and strict
   `ref*sorted`, or `4` and zero payload bytes. Then the body follows.
7. **Member list (candidate M6; WP-877).** Whether a class is local is known from
   where its rows stand, and so whether its list is a candidate. The decoder
   reads one site byte `b`:
   - `b == 0`: decodes the strict list (`uv count`, then `count` 32-byte keys);
   - `b == 3`: decodes `uv count` and `count` keys, then `uv count` and `count`
     32-byte relaxed digests.
   The byte is there also in the list of a class without an assertion, so a
   strict `count` of 0 or 3 can never be read as a site byte. A relaxed digest
   stands for the tree of the assertion outside of its own sites, by this proof for
   that unit.
8. **Fact list `list'` (candidate S3).** If `list'` is empty (`len == 0`), the
   unit has no relaxed fact list. Otherwise `list'` begins with `uv count`
   (`count >= 1`), and each entry begins with its `uv` kind tag:
   - `FACT_FOUND (1)` or `FACT_OPER (2)`: deterministically followed by one
     site byte `b` (`0` + strict `ref*sorted`, or `1` + zero payload bytes);
   - `FACT_ALIAS (3)`, `FACT_CHOSEN (4)`, `FACT_PROFILE (5)`, `FACT_ROUND (6)`,
     `FACT_REDECL (7)`, `FACT_CONVERSION (8)`, `FACT_OWNER (9)`,
     `FACT_MEMBER_FOUND (10)`, `FACT_ALIGN (11)`,
     `FACT_DESTRUCTOR_QUALIFIER (12)`: followed by
     their exact self-delimiting strict payloads unchanged.
9. **Nested streams and grammar-determined states excluded.**
   - **Distinct stream ids.** Any type digest (`type_nesting`), key (`in_key`),
     constant digest, candidate stream, sorted sub-stream, `dropped`, or `probe`
     walk writes into a distinct `Stream` (different stream id from the unit's
     own stream), so it emits no site byte; the outer `stream'` sees only its
     fixed-size digest or strict bytes.
   - **Same-stream states determined by grammar position.** `spelling_off`,
     `profile` (`unit.expr.profile.is_some()`), `detached`
     (`unit.local.detached`), and `numbering` (`local::numbering_mode`) can
     suppress site bytes while writing into the same stream. This is sound
     because each of these states is uniquely determined by grammar position in
     the stream:
     - `spelling_off` is raised and lowered only around fixed, grammar-determined
       canonical sub-productions: canonical profile expressions and
       requires-clauses (`expr_dep::profile_expr`, `expr_dep.rs:442`, `:475`),
       canonical nested-name-specifiers (`Walk::write_written_nns`,
       `types.rs:748`), canonical template argument lists (`Walk::write_args`,
       `types.rs:829`), template-parameter default canonical writes
       (`templ::decl_maps`, `templ.rs:609`), and own-spelling profile writes
       (`own_spelling.rs:864`, `:887`, which also write into fresh streams);
     - `profile` is entered and exited only at `expr_dep::profile_expr`;
     - `detached` (`local::detached`) is entered and exited only when walking
       dependent expressions inside types (`Walk::write_type_expr`,
       `types.rs:929`, `:931`, which also runs under `type_nesting > 0` in a
       type stream);
     - `numbering` runs only during the `local::number_all` pre-pass (before
       any kept unit stream is opened), never inside a kept unit stream.
     Hence at every byte offset of `stream'` the decoder knows
     deterministically whether a candidate carries a site byte or raw strict
     bytes.
10. **Conclusion and strict-equality corollary.** By structural induction over
   the prefix-free decode above, two determinate units with equal `stream'` and
   `list'` have identical trees, types, references, and values at every
   non-site position, with sites at the exact same candidates and of the same
   kinds. If in addition every site has equal strict `payload` digests, the
   strict streams and fact lists are byte-identical (up to BLAKE3 collision
   resistance), so the strict unit digests cannot differ (`verify.md` §4 step
   2r treats that contradiction as a `CompareError`).


### 8.2 A declared dependent token (WP-294)

A rename that edits a dependent name declares the token it wrote
(`Declared.tokens`, `spec/verify.md` §2; `spec/landed/edits/WP-154.md`):
a post-image file, a byte range, the name before (`was`) and after
(`now`). Only the verify job's walks of the post-image are given the
tokens (`Options::tokens`): step 1's, and step 6's second parse that
locates the findings (whose digests must be step 1's, else the observer
is `unverifiable`); every other walk is given none and nothing below
runs.

Before any unit is written, the walk decides, for each pattern node of
a dependent name (Kiln `spec/ast.md` §18.9.4: `PatternNode::Expr` of an
`UnresolvedLookupExpr`, a `DependentScopeDeclRefExpr` or a
`CXXDependentScopeMemberExpr`), whether it is **respelled**:

1. its entry's name range (§18.2, the name alone), taken to where it is
   spelled, starts at a declared token's file and `lo`, and the node's
   name is the identifier `now`;
2. **every** row of the entry in this parse (Kiln's per-specialisation
   table, §18.9) has an entity, and that entity's origin
   (`slip_kiln::written::origin`) gets its key, under the run's rules and
   ownership, through a rule that applies to the origin and whose `name`
   is `now` and `to_name` is `was`. An entry with no row is respelled
   too (no specialisation of this observer depends on it); whether its
   token is verified is the run's (below, "Homes and cover").

A respelled node writes its name as `Name::Identifier(was)` (the name
word of `digest-kinds.md` §4.6) wherever the name is written into a
unit's own stream; inside a key, a type or a profile it is written as
spelled. Nothing else changes: the found set of an unresolved call is
written as before (its references mapped by the rules), each
specialisation writes the entity it resolved to by its mapped key, and
every other name of the holder is compared as before. So the holder's
digest is equal only when the token is its one difference and each
instantiated use denotes a renamed subject; a node that fails rule 2 is
written as `now` and the holder is `changed`.

The walk counts `digest.tokens.at_token` (pattern nodes at a token
with its new name), `digest.tokens.respelled`,
`digest.tokens.rows_failed` and `digest.tokens.without_rows` (the nodes
respelled whose entry has no row), only when given tokens.

**Homes and cover.** For each entry it respelled the walk records its
**homes** (shard section 39, `token_homes`, `spec/model.md` §8.14): the
units whose own stream wrote the name, each as `(key, digest, ordinal)`,
the ordinal being the entry's rank among the token's entries with that
unit as a home, in the order of their name locations. A write is traced
to the unit being written when that unit's stream is hashed; the digest
names the unit, which must be the one unit of the observer with that
digest and determinate. The writes of the numbering mode are no digest's
and are not traced. An entry is `complete` when every write was traced.
The run then decides each token (`slip_verify::tokens`,
`spec/landed/edits/WP-154.md` §6.7 as WP-294 builds it):

- An entry with rows is **vouched** in its observer: each row binds a
  renamed subject (rule 2).
- An entry with no row is **covered** when it is complete, has a home,
  and another observer of the run whose state is `verified` vouches an
  entry of the same token whose homes include every home of it: the same
  key, the same digest, the same ordinal. One observer's evidence never
  covers another observer's different copy of the pattern.
- An entry with no row that is not covered is **not instantiated**: no
  observer of the run instantiates that copy. Its token is residue of
  category `dependent` with the reason `not_instantiated`
  (`spec/edits.md` §8.4): the edit is written, the state is
  `verified_with_residue`, the site is listed, and the exit is a
  mention's (a label: it asks for no `--allow-residue` and alone leaves
  the exit status 0).

**What it does not check.** It reads the post-image's rows only. What
the name bound before is compared through the units that write it (each
specialisation); where none does and the outcome is equal, a different
binding is not seen (`spec/landed/edits/WP-154.md` §6.2, "It is
one-sided"). A token no observer instantiates is not verified: it is
the residue above, never silent and never accepted as verified.

## 9. Values that come from names and positions

`__func__`, `__PRETTY_FUNCTION__` and the fields of `std::source_location`
are written **symbolically**: as the builtin and the entity they are of,
not as their value. So, by the rules of the second list, are literals that
come from the expansion of `__LINE__`, `__FILE__`, `__COUNTER__`,
`__DATE__`, `__TIME__` and their relatives (not yet: Kiln does not say
that a literal came from one, `digest-kinds.md` "Literals from builtin
macros"; they are written by value).

**What a name-derived string's digest holds.** Where such a string is only
passed on, its content is not part of the unit's digest, whatever changes
it: the declared rename, a requalification, a respelling of the enclosing
function's signature. Where the program reads it at compile time, the
content is written by value (below). `__PRETTY_FUNCTION__` and
`std::source_location::function_name()` print more than names (the
enclosing function's parameter and return types as written, an alias, an
elaborated keyword, a qualifier as written, template parameters' names;
Kiln's `kiln_ast/src/dump/pretty.rs` `pretty_function`): that is content,
and equal in the unit digest by this rule. A second, informational digest
of the bytes of every name-derived string a unit holds symbolically is
compared by the verifier and reported ("The names digest", below).
`__func__`, `__FUNCTION__` and
`__builtin_FUNCTION()` hold the unqualified name only; a conversion
function's names its canonical type.

**A symbolic value has the identity of the object it stands for**: two are
written alike only if they are the same string, or the same
`std::source_location::__impl` object, of the same entity. A string of a
`PredefinedExpr` is written as its `PredefinedKind` and the function whose
name it holds, as any reference to that entity is written (so a rule maps
it); a function name of the source-location builtins as plain or pretty
and its context; an `__impl` object as the function of the first use that
built it, that use's ordinal among the function's uses that build one (every
use counted, also one whose object an earlier use of the same file,
function, line and column built), and the bytes of the file
name it points to, written as a `__FILE__` literal's bytes are, so the two
cannot disagree (its line and column are dropped; its file is not). The
function a `PredefinedExpr`'s string belongs to is looked up in whole
definitions: the body, a function-try-block's handlers, a constructor's
mem-initializers, and through the `#include` of a body that comes from
an included file.

The uses of a source-location string are taken **by content**: every use
of a string of these bytes, so the `"get"` of `a::get()` and of
`b::get()` is one string (Kiln made one object per content until Kiln
WP-3000, `50ee80489`; it makes one per content, kind and declaration
since, in the pin since WP-163, and the rule reads the content as
before). Such a string is written as the context of its uses only where
**every use** of a string of its bytes in the translation unit is of one
kind and in **one entity** (a lambda or
a local class of a function is another entity) whose name of that kind
the bytes are; otherwise by its bytes. **What equal means for a name
string**: two are equal when their bytes are equal, or when their bytes
differ exactly as a rule says the name of one certain entity changed; the
symbolic form is the permission to follow a rename, written only where
the string is certainly that entity's. So a function of the same name
gaining or losing a use of the string moves every holder of it between
the entity's form and the bytes: a cost
(`spec/landed/digest/WP-115.md`, item 1). An `__impl` object built **outside
a function** (a namespace-scope initializer, a default member
initializer used by an aggregate initialization there, a default
argument evaluated there, a variable template's specialisation, a
lambda's init capture) is numbered, by its first use, among the uses of
the **declaration that holds it** (the variable or field whose
initializer holds the use, or the function whose parameter's default
argument does), in its own order, every use counted, written with that
declaration; only a use no such declaration holds (an enumerator, a
bound) is numbered among every such use of the translation unit. A pretty name's identity also holds the names of the
named local types and block-scope aliases its printed signature
mentions, which no rule maps. A string is written so
only where its bytes are what Kiln prints for that entity of that kind;
anywhere else, and for a file name (which no declared rename changes), its
bytes are written. A pointer into such a string keeps its offset by value.
The local scope names of the entity (WP-040's `write_scope_names`) are part
of a name string's identity, in both modes. So when a computation at
compile time consumes a name or a line and returns one of two strings or
objects, which one it returned is in the digest (`digest-kinds.md`
`PtrBase`).

The expression's **own type** is symbolic with it where the value is
passed on. The array type of `__func__` and its kin (`const char[N]`, `N`
the length of a name) is written as that builtin's type, without the
bound, where the array is converted to a pointer, which passes the value
on and nothing of its length; anywhere else the array itself is read and
its type is written by value (`digest-kinds.md` §4.2 rule 8).

Whatever **consumes** such a value is written by value as always, so a
real change is seen: an array bound from `__LINE__`, `sizeof(__func__)`
and every other operator that reads the array's type (`alignof`,
`decltype`, `typeid`, a type trait, a range-`for` over it), the length of
a name deduced as a template argument, a variable declared with the
array's type or a reference to it, a constant computed from the
characters. A constant computed from such a value is written by value
where it is written: as a template argument, an array bound, an
enumerator, a variable's value, a `constexpr` function's result used as
any of these. Where a constant is computed but not stored, what it reads
is written by value: in a `static_assert` condition and in the operand of
a constant expression whose value is not stored. So it is in a key and in
a type, which name one entity of the parse whoever asks. A block-scope
variable has no `value` unit and the function's uses read its value
without writing it (`digest-kinds.md` §11.3): its value is written with
its declaration in the function's mode (a pointer to a name passes it on),
and a use read by value (in a `static_assert` condition, a key, a type)
writes the variable's value by value.

Why the type goes with the value: a declared relocation says that names
change, and a value that is a function of a name changes by exactly that,
as a mangled name does. `assert` expands to `__PRETTY_FUNCTION__`; were
its length a fact, no function that asserts could be relocated and
verify. A program that observes such a string (a log that is parsed, a
registry keyed by it) is told by the report, not by the verdict
(`verify.md` §4.4, §7.1).

**The names digest** (WP-112). Beside its digest, a unit has a **names
digest**: `H("slip.names.v1", entries)` of the bytes of the name-derived
strings it writes symbolically, as Kiln evaluated them, in the order the
walk writes them. A unit that writes none has no names digest (not the
digest of nothing). The entries, each after what the symbolic form holds,
so that two strings swapped are seen:

| Entry | Fed where |
|---|---|
| `uv 1`, the `PredefinedKind` (0 `__func__`, 1 `__FUNCTION__`, 2 `__PRETTY_FUNCTION__`), `bytes` | a `PredefinedExpr` written symbolically, or a string a pointer names that is one |
| `uv 2`, `uv 0` plain or `uv 1` pretty, `bytes` | a source-location function name a pointer names; a `__builtin_FUNCTION()` (plain), also at a use of a default that passes it on (below) |
| `uv 3`, `bool` has one, `bytes` | the function name an `__impl` object points to (what `function_name()` returns), from a pointer to the object or a `__builtin_source_location()`, also at a use of a default that passes it on (below) |
| `uv 4`, `digest` | the names digest of a constant a pointer names, where the walk writes the constant by its content digest (the constant's own entries, memoised with it) |

An entry is fed only where the value is written symbolically: never where
it is written by value (`by_value` raised: a key, a type, a
`static_assert` condition, a template argument, a constant computed and
read), since the unit's digest already holds those bytes; never while an
owner is being numbered (§11's numbering streams are not the unit's) nor
for a candidate stream of `canonical_decl` (the chosen one is written
again). An operator that reads only the array's type (`sizeof(__func__)`,
`alignof`, `decltype`) writes the length by value and leaves the string
symbolic, so the string is fed too: the unit differs and notes. A
`std::source_location`'s `function_name()` is fed; its `line()`
and `column()` are not (any edit above moves them: `verify.md` §8), and its
`file_name()` is not, because it is written by value (above). A string
reached twice is fed each time it is written: two uses of one string
object, or two uses of one default, feed two entries; a back-reference
(§4.3) writes no string and feeds nothing. A unit resolved into another (an inline body, an
instantiation's `<definition>`, §6) feeds the entity's unit: the strings
of an instantiation's body are its key's (`h<int>(int, int)`), each
instantiation its own; a pattern's dependent string has no bytes (Kiln
evaluates none) and feeds nothing. `typeid(T).name()` is not a constant
in Kiln (the call is written as a call): nothing to feed. `__FILE__` and
its kin are literals written by value.

**Defaults at a use** (WP-112, R2). A default argument or default member
initializer is written once, with its declaration (§7 "Shared nodes"), but
the source-location builtins in it are evaluated at each use
(`CXXDefaultArgExpr`, `CXXDefaultInitExpr`), as the function the use is
in. The principle: a use contributes the value of the immediate
invocations evaluated at the use, written as every constant is written.
Kiln does not evaluate them per use (it holds one value of each, `default_imm`,
evaluated in the declaration's context, contrary to CWG 2631), so the
digest does not infer from that value whether the use's inputs are passed
on. At each use, for each `__builtin_FUNCTION()` and
`__builtin_source_location()` its default reaches, through nested defaults
(a default argument inside a default argument or a default member
initializer, the rebuilt default where Kiln rebuilt one for the use), in
walk order, after the use's rows:

- (a) one that is the operand of no immediate invocation is passed on: the
  use's value (Kiln's `source_loc` of the use: the plain function name, or
  the `__impl` object's function name) is fed, as at a `SourceLocExpr`,
  and the local scope names are written once after them (as there).
  Nothing by value.
- (b) one that is the argument of `std::source_location::current`, and of
  no other immediate invocation, is passed on, as (a). `current` is
  identified by the entity: the static member function `current` of the
  class `source_location` of namespace `std`, inline namespaces skipped,
  every argument absent (its default) or itself a source-location builtin.
  Not `std::experimental`'s, nor a derived or wrapping class's, nor a user's
  `mine::source_location::current`.
- (c) one that is an operand of any other immediate invocation is
  consumed: the use's value is written by value in the unit that holds the
  use (`bool` pretty, `opt`, `bytes`: the plain function name, or the
  `__impl` object's function name where one is built; never the file, the
  line or the column), cause-free (the unit stays determinate), and nothing
  is fed for it. Where the use reaches a builtin of (a), (b) or (c), its
  rows are followed by `count`, the number of (c), and then theirs. (c)
  over-approximates: an immediate function that passes the name on (a
  user's `id(p)`, `mine::source_location::current`) makes the use's unit
  differ under a rename that changes the name. Those false findings go
  away when Kiln evaluates the invocations per use (`spec/landed/verify/WP-112.md`
  "For Kiln").
- (d) a use whose default reaches none of these, or where Kiln recorded no
  values at the use, writes nothing more. Nor does a use that is itself
  inside a `ConstantExpr` (`current()` written in a body, `pick()` an
  argument of an immediate invocation there): that invocation is evaluated
  where it is written, its value is written as every constant is (a name
  it passes on fed with it), and the use's inputs are its operands. A
  nested use met where the default itself is written, with its
  declaration, is judged by these rules with the values Kiln recorded for
  it there (the declaration's context), as a `SourceLocExpr` written there
  is.
- A body written in place inside an expression (a closure type's members
  at its lambda-expression, the members of a local class declared in such
  a body or anywhere else: whatever `local_type` writes) is an evaluation
  context of its own, also inside a `ConstantExpr`: a use in it is judged
  by (a) to (d) as in any body, not as an operand of the invocation
  around the lambda-expression (`pass([] { log(); })`, a consteval
  constructor taking `+[] { log(); }`). The reason: the body runs where it
  is called, not where the constant is evaluated, and the constant's value
  is the closure, not a name. Where the constant's value also holds a name
  the body passes on, feeding it is at worst a note too many, never a
  wrong equal.
- A use the walk writes by value (`by_value` raised, above: inside a
  constant the walk does not see the result of, such as an immediate
  invocation in a default argument, which Kiln evaluates per use and has
  no value for at the declaration) writes every builtin it reaches as (c),
  fed for none, as a `SourceLocExpr` there is written by value (WP-115's
  known cost C1).
- What a default reaches does not depend on the use: it is computed once
  per translation unit for each default expression (the shared one, and
  each rebuilt one) and memoised; a nested default is composed from its
  own answer. A default met again while it is being walked (a default
  that reaches itself, which is ill-formed: "recursive evaluation of
  default argument") contributes nothing the second time, and an answer
  that met one is not memoised, so every answer is the same wherever the
  walk began. The walk is bounded by the defaults' sizes. A default whose
  own expression has more than 65,536 nodes, or a nesting of more than
  65,536 defaults, makes the unit holding the use indeterminate,
  `Unsupported("default/reach-limit")` (§10): the walk never gives up
  silently.

A `__func__` or `__PRETTY_FUNCTION__` in a default is none of these: Kiln
records no value of it at a use (its value is its declaration context's,
`""` outside a function), and it is written, and fed, where the default is.

Per key (`model.md` §8.7): a key with one unit that has a names digest has
it; a key with several has `H("slip.names.key.v1", count, digests)` of
them in its units' order. Its file and name are its first such unit's.

The names digest is never part of a unit's digest, a group's or `tu`:
no unit digest changes by it. Its mutations and the cases that pin each
decision are in `spec/landed/verify/WP-112.md`.

**Stringised literal candidate (`Relax`, G-str; WP-188).** Under `Relax` (§8.1),
every `StringLiteral` written into a unit's own stream is an `(L)` candidate
spanning its contiguous strict payload (`ty`, `StringKind`, and `string`). Byte
`0` keeps the strict payload; byte `2` replaces it with marked content carrying
the literal's `StringKind` tag, element type digest (without array bound, read
from `type_memo` with no side effect on the strict walk), part count, and in
order `uv 0, uv len, bytes` for each maximal unmarked stretch and
`uv 1, uv len, payload` for each marked run (`marks` records the claim ids in
order).

A **markable edit** (WP-188: claim kind 1 only; kinds 2 and 3 come with WP-190)
is a span of an `OVLY` version 2 overlay (`edits.md` §7.1) with a non-empty pre
range (`pre_lo < pre_hi`) whose post range `[post_lo, post_hi)` is **exact**ly
the range of one spelled obligation `(file, lo, hi, key)` and no second
obligation at that range; its marker payload is `uv 1, key`. `Relax.edits` is
empty without a namespace rule, for a version 1 overlay, or in the tree form;
the pre-image walk reads `[pre_lo, pre_hi)` and the post-image walk reads
`[post_lo, post_hi)`.

A `StringLiteral` candidate is admitted as a **string site** (byte `2`) iff all
five conditions hold (any failure keeps byte `0`, strict):

1. **Use (WP-526).** Require `by_value == 0`. The ordinary proof is an
   operand, through parentheses only, of an `ArrayToPointerDecay` written
   in the same stream. When there is no such decay, a dependent call
   can instead defer observation to its instantiations. Query Kiln's
   `stringized_literal_holders` with this literal's `ExprId` in this
   image. Require an exact, nonempty answer and the aggregate verdict
   `Deferred`. This proves that at least one direct holder defers use
   and that every other holder either defers use or proves a runtime
   decay. `LengthObserved`, `Unknown`, an inexact enumeration and a
   missing record all fail this proof. A lambda's direct holder is its
   call operator. No holder is inferred from a name or location.
   Keep the proof kind in memory, distinguishing a deferred pattern
   with a concrete decay from one with only deferred uses. Both use the
   existing string site byte and marked content. A literal whose array
   is read itself (`sizeof`, array initialisation, reference to array) and
   the initializer of a `constexpr` pointer stay strict. The argument of a
   compiler builtin that takes a pointer does not: with
   `__builtin_object_size` or `__builtin_strlen` it has the conversion in
   its own stream. It is accepted although its value changes when the
   call is evaluated at run time, or initializes a variable that is not a
   constant. A constant here is a `constexpr` variable, or a `static` or
   namespace-scope `const` variable of integral or enumeration type that
   is neither `volatile` nor `thread_local` and whose initializer is a
   constant expression (one that calls `__builtin_object_size` with type 0
   or 2 on the literal is not). As an enumerator, a case label, an array bound or the
   value of a constant, the changed value is a finding, in a template for
   each instantiation. In a template that no unit of the run instantiates
   it can be accepted, and is not listed.
2. **Stringise origin.** Ordinary `StringKind`; walking zero or more plain
   `Origin::Arg` hops from `loc` (each with `ParamUse::Plain` at `use_tok` and
   not `ExpFlags::REGROUPED`, cycle-checked and bounded at 256 hops) reaches
   `Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. }` at
   `made_loc`; `pp.made(sm, made_loc)` has `arg` and neither `va_opt` nor
   `invalid`; `e` is not `REGROUPED`. Any non-`Arg` intermediate hop (such as
   `MadeKind::Paste`), any paste-operand hop (`ParamUse::PasteOperand`,
   including placemarker paste `a ## b`), or a middle macro that re-stringises
   the literal (`#`) fails closed and stays strict.
3. **Literal pieces.** `Ast::string_token_locs` supplies the source-ordered
   locations of every literal token. Exactly one reaches the recorded
   stringise origin. Decode that piece from `pp.made_text` and every adjacent
   piece from its Kiln token spelling. Each piece must be an ordinary string
   without a user-defined suffix. Concatenation must reproduce the complete
   AST value. The prefix and suffix bytes are unmarked content.
4. **Alignment.** `PpRecord::stringized_tokens` supplies the argument tokens
   and their actual space flags. With at least one token, the raw Kiln
   spelling and the recorded separator of each token must reproduce the
   decoded stringised piece exactly. Unrecognized or unsupported spellings
   keep the strict payload.
5. **Edited tokens and run boundaries.** Each `t_j` spelled in a real,
   un-recoded file (`!is_written_in_scratch_space`, `load_report.is_clean()`)
   matching a markable edit `m` whose range for this image contains `t_j`
   completely is edited by `m`; a partly covered token fails closed. Each
   maximal monotonic run of consecutive tokens edited by one `m` must begin at
   `m`'s `lo` and end at `m`'s `hi` (else the literal is strict). At least one
   marked run is required. Every separator `s_j` outside a marked run (between
   unmarked tokens, immediately before or after a marked run, and between two
   adjacent marked runs) is written into unmarked content so that no byte
   outside the markable spans is dropped; only separators strictly inside one
   marked run are absorbed into that marker. Beside the digest the site has them
   as `spaces`: for each token of a run but the first that has a separator before
   it, which run it is and how many tokens of the run follow. They are in memory
   only, and step 2r compares them (`verify.md` §4;
   [WP-929](landed/verify/WP-929.md)).
   A `t_j` spelled in a `#define`'s replacement list (tier 2, `verify.md`
   §10.2; WP-369) is matched the same way, by its spelling bytes, to a
   markable edit at that body range; the pre-image claim (`verify.md` §4.4)
   then requires the name's reference in every expansion of the definition
   to have `K`, so a body token that one expansion only stringises
   (`XSTR(CALL())`) or binds elsewhere keeps the literal strict. For a call
   under a namespace rule (`verify.md` §10.2 rule 6) the claim holds instead
   if every expansion selects in the post-image what it selected in the
   original. An expansion that selects another overload than `K` on both sides
   holds. One that only stringises the token still keeps the literal strict.

Fail-closed shapes (accepted at the cost of a `changed` finding): a span on
`legacy::g` inside a global-qualified `::legacy::g` (only a span covering the
full `::legacy::g` matches `whole_written_range`), a span covering a full
template-id such as `legacy::f<int>` (only a span covering the template name
`legacy::f` matches the written reference), a requalified macro body forwarded
through `XSTR` where some expansion of the body is only stringised (the
claim's every-expansion check, `verify.md` §4.4; before WP-369 the edited
tokens on a `#define` line had no written-reference file range at all), a
name that is the whole
expansion of an invocation nested in the argument, such as
`ASSERT(F(legacy::f)())` with `#define F(x) x` (Kiln's file range for it is
the invocation, so the pre-image claim does not hold in step 4), and a
line splice directly before a token such as `acme::T \\\nacme::C` (Kiln locates
the token at the backslash, as clang does, so the token counts as partly
covered; indentation after the splice aligns normally).

## 10. Indeterminate units

A unit is **indeterminate** when its digest cannot be trusted to mean what
this spec says:

- it contains an invalid declaration (other than a silent substitution
  failure classified by `DeclArena::subst_failed`, §8, WP-136: kind 4
  `ClassPartialAmbiguity` is written as a never-instantiated
  specialisation, kind 6 `OtherTrapped` is `Unaccounted("decl/trapped")`,
  and an unmarked `INVALID` declaration is `Cause::Error`), an
  error-recovery expression or a type that contains an error;
- a `Ref` reaches a declaration that failed substitution and is no entity
  (`Unaccounted("ref/failed-substitution")`, §8, WP-136);
- it contains a kind or a value that `digest-kinds.md` marks `unsupported`;
- it holds a type whose sugar meets a typedef whose declarations do not
  all carry the same alignment, or it is that typedef
  (`Unsupported("typedef/alignment-by-declaration")`, `digest-kinds.md`
  §4.2 rule 9: Kiln's `alignof` and its cached layout read different
  declarations);
- its key collides with another entity's (§3.4);
- it holds demand-driven state that `digest-kinds.md` could not assign to a
  derived unit;
- its entity's declarations are given different visibilities by the
  namespace openings around them (`digest-kinds.md` §1.7 items 4-5), so a
  symbol's visibility depends on where each use is
  (`visibility_by_use`, WP-113);
- it holds a use of a default too large for the walk to follow
  (`Unsupported("default/reach-limit")`, §9 "Defaults at a use");
- it holds an operator whose callee or associated set
  `slip_kiln::written::operator_exprs` gives as `Unknown`
  (`OperatorCallee::Unknown`, `AssocSetResult::Unknown`;
  `spec/landed/edits/WP-176.md`, `spec/landed/digest-kinds/WP-191.md` §8),
  for any consumer that reads those facts. An `Unknown` associated set is
  never an empty one: a consumer that reads it as empty would claim that
  no namespace or class can supply a candidate, which is what the set
  could not establish. No consumer reads these facts at this pin; the
  rule binds the first one (WP-191 fix round 2 N-1).

**No unit vanishes.** An entity that §2.1 makes a unit and whose key
cannot be formed (an unexpected parent or name, a cycle, a kind whose key
is not written yet) is still a unit: it is written under a fallback key
(its own kind; parent the nearest enclosing entity that has a key, else
`root`; name `content`; `disc` the unit's digest) and is indeterminate.
A declaration of a kind that has no key kind at all makes the unit of
the nearest enclosing entity indeterminate, the order unit at the top
level. A key built from an indeterminate key (its parent's, its
template's, one in its discriminator) is indeterminate for the same
cause.

**A collision does not travel.** Collisions are found after the walk,
when the keys of the whole translation unit are known: the mark is put
on the units that share the key, and only on them. A unit that refers to
one of them wrote the shared key in its stream during the walk and stays
determinate. This is sound because a collision is never silent: each
colliding key is an `indeterminate` finding (`verify.md` §4 rule 1, or
`derived_indeterminate` for derived units), so an observer with a
collision is never `verified`. The per-unit "unchanged" of a referrer is
then one line of a report that already fails; it is not a claim Slip
makes on its own.

**Every cause is kept (WP-341).** A unit keeps every cause its stream
met, each once: in the order met, except that `pending` comes after
every other cause. Its **first cause** is the one the walk kept alone
before WP-341 (the first met; another replaces `pending`), so a
report's first cause did not change; the others are the causes the
first used to hide, such as a `substitution/row-miss` behind a
`substitution/diverged`. A unit takes the causes of what it writes: of
a nested stream written into it, every cause; of a digest it writes
(a type, a key, a discriminator, a memoised part), that digest's first
cause, as before; of its key, the key's first cause. An operand unit
puts its parent's causes before its own. A key's causes
(`Output::all_causes`) are those of its indeterminate units in
`(key, digest)` order, so its first is `Output::causes`'. Causes write
no bytes: no digest and no verdict depend on which, or how many, a unit
has.

Its digest is still computed and recorded, with the `indeterminate` flag.
Verification treats an indeterminate unit as different from every unit.
The number of indeterminate units is a counter (§12) that the corpus
baselines gate: on a corpus that parses without errors it must be zero
before M1 closes, or each remaining cause is listed in "Open questions".

Digests are produced only for an observer whose shard is `ok`.

## 11. The `digests` section

Section 22 of the shard (`spec/model.md` §8; id 19 retired by WP-143).

```
Digests     := scheme: uv                  38; changes whenever any stream, key or table of this spec changes (rule below)
               tu:     digest              H("slip.tu.v1", list<GroupSum>), groups in the order below
               groups: list<Group>         sorted by (class, file)
               alt:    opt<AltDigests>     WP-143: present only when some unit has an alternate

Group       := class:  GroupClass
               file:   bytes               the subject path of a file; empty for class `tu`
               count:  uv                  units in the group
               indeterminate: uv           units in the group with the indeterminate flag
               digest: digest              H("slip.group.v1", list<Unit>) over the group's units,
                                           each unit's flags without bit 1
               units:  opt<list<Unit>>     sorted by (key, digest); present when detail was asked for

AltDigests  := tu:         digest              H("slip.tu.v1", list<GroupSum>) taking each group's
                                               AltGroupSum (indeterminate = 0) where present and its
                                               written GroupSum otherwise (`tu_alt`)
               groups:     list<AltGroupSum>   sorted by (class, file); one per determinate group with alternates
               alternates: list<Alternate>     non-empty, strictly ascending by all fields

AltGroupSum := class:  GroupClass              declared or tu (never derived)
               file:   bytes
               count:  uv                      units in the group's alternate unit set
               digest: digest                  H("slip.group.v1", alt_group_units(units, group_alts))

Alternate   := class:          GroupClass      declared or tu (never derived)
               file:           bytes
               written_key:    digest
               written_digest: digest
               alt_key:        digest
               alt_digest:     digest          (alt_key, alt_digest) != (written_key, written_digest)

GroupSum    := class, file, count, indeterminate, digest
GroupClass  := declared = 0 | derived = 1 | tu = 2

Unit        := key: digest, digest: digest, flags: uv      flags bit 0: indeterminate; bit 1: emitted
                                                             unreferenced (WP-155, below); bit 2: operand
                                                             unit (WP-156, below); bit 3: substitution
                                                             attempt (WP-318); bit 4: a friend that an
                                                             instantiation defines (WP-631, §2.1a), on an
                                                             indeterminate unit of the `tu` group only;
                                                             other bits must be 0
```

For a determinate group `(class, file)` with non-empty alternates `alts`,
`alt_group_units(units, alts)` is the set `(Qg − {a : (a, b) ∈ alts}) ∪
{b : (a, b) ∈ alts}` sorted and deduplicated by `(key, digest)` (with
flags 0 on added units). A group with `indeterminate > 0` never has an
`AltGroupSum`. `alt` is `None` whenever no unit has an alternate, so an
image digested under the empty table or a table that gives no namespace a
second view key has `alt = None` and identical digests (`tu`, every
group's `digest`, every unit's `key` and `digest`). WP-143 retires
section id 19 and assigns id 22 to `digests` (`spec/model.md` §8);
`scheme` stays 3 because no stream, key or table row changes and no
baseline is voided.

From the first release, `scheme` changes with every change to a stream,
a key or a table of this spec, without exception. Before that release no
shard outlives the build that wrote it (shards are stored by plan, and
the cache keys of `spec/exec.md` that will replace the plan name the
tool's version), so no shard of one scheme meets a reader of another, and
`scheme` changes before then only when a change makes units differ that
compared equal under some rule table (a wrong equal closed): a recorded
baseline of the earlier scheme must then be recorded again. Such changes
that land before any baseline of the current scheme is recorded share its
number: the number exists to void recorded baselines, and there is none
to void. It is 2 since WP-113 (the row `enclosing`, `spec/digest-kinds.md`
§1.7); WP-107's rule 9 (an aligned typedef is written as sugar,
`spec/digest-kinds.md` §4.2) landed in it the same day, before a baseline
of scheme 2 was recorded. WP-140 (a namespace's unit in each view,
§3.4) changes no stream, key or table row and no existing unit: it adds,
to a post-image digested under a table that maps a namespace's chain, a
unit for each namespace that holds something in its other view. Which
comparisons that can change, and how: the pre-image's namespace unit
that had no partner (`removed legacy`) gets one, so that difference
becomes equal when the digests agree, or `changed` when they do not (an
attribute or `inline` of the namespace's openings); a view unit with no
partner is `added`, which happens only in an observer that already
differs (an owned entity keyed under it has no partner either: a
pre-image entity under `legacy` implies a unit `legacy`); a view unit
whose key is another unit's with a different digest is a collision,
indeterminate (fails closed). No comparison goes from a difference of a
member to equal. No baseline of scheme 2 is recorded, so it shares the
number.

It is 3 since WP-155: a unit carries flag bit 1, **emitted unreferenced**,
when it holds the definition of an entity the translation unit emits
whether or not anything refers to it (the rule, and the Kiln fields it
reads, are `spec/landed/verify/WP-155.md` §1): the resolved unit
`definition` of an entity of the definition class (`digest-kinds.md`
§11.9), else the entity's own unit. The flag is part of no unit's digest
(no stream, key or table row changes: every unit digest is what it was
under scheme 2), nor of the group's: `group_digest` hashes a unit's
flags without bit 1, so every group digest and `tu` is what it was under
scheme 2 too. The scheme moves because a shard of scheme 2 holds no
mark: compared with one of scheme 3, a one-sided marked unit would be
read as unmarked, a wrong `verified` (`verify.md` §4 step 3). The move
voids every recorded baseline of scheme 2 (its digests stay valid, its
marks are missing): the shard goldens of `crates/slip_model` are blessed
again with the package; `bench/baselines` and the corpus invariants are
the supervisor's to record again. WP-155's fix round changed which units
are marked (below), not the format; no baseline of scheme 3 was recorded,
so it shares the number. WP-141 landed beside it saying "`scheme` stays
2" (`spec/landed/digest/WP-141.md`): written before this move, it reads
as "no move of its own"; its changes are under 3 for the same reason.
WP-158 (§2.2 "Every instantiation has a unit") changes no existing
unit's stream, key or table row; it adds units (a local specialisation
reached without a call, an instantiated default argument of a local
function) that the stream of no unit held before. That closes wrong
equals (an instantiation that binds otherwise and that no unit held
compared equal), the case this rule moves the number for; but no
baseline of scheme 3 is recorded (the shard goldens of `crates/slip_model`
are unchanged by it, `bench/baselines` was last recorded under WP-050,
and the corpus invariants are recorded by the supervisor at the merge,
who confirms none was), so it shares the number 3.
WP-163 (the Kiln pin `60fb5ab9d`) adds rows, all `out` or `unsupported`
(no stream reads them), and changes streams only where Kiln's facts
changed or where Slip reads them again in the old way
(`spec/landed/digest-kinds/WP-163.md`). Two changes close wrong equals:
an instantiation's parameter attributes now include the ones it
inherits from a later declaration (Kiln WP-3407), and a class's hidden
using-shadow is made in either member order (Kiln WP-3145). No baseline
of scheme 3 is recorded since WP-158, so it shares the number 3. The
supervisor confirms that at the merge.
WP-173 (the Kiln pin `040bc36bf`) adds two rows, `ColdDeclData`
`written_decl_type` (`unsupported`, WP-156) and `VarSpec`
`0-static-init-fact` (`out`, off by default); no stream reads either,
and no existing determinate unit's stream, key or tag changes
(`spec/landed/digest-kinds/WP-173.md`). `scheme` stays 3 (confirmed by
the supervisor at the merge).
WP-156 (§2.4, operand units) adds units (an operand unit, a key of a
new kind under its parent) and changes existing streams in one place:
an instantiated class's lists name its member templates that are
derived units (`digest-kinds.md` §5.5 `members-other`), so the
definition streams of such classes change (B3). It closes wrong
equals: a name in an operand that only a type or a value holds bound
otherwise and every unit compared equal (pitfalls N47, N48). Its fix
round 5 adds flag bit 2, **operand unit**, set on every unit of key kind
`Operands` (a function of the key, so no comparison of equal keys can
differ by it): `spec/verify.md` §4 step 3 reads it to tell a one-sided
operand unit, a finding unless its parent is on the same side only,
from any other one-sided derived unit. Unlike bit 1, it is in the group
digest (`group_digest` drops bit 1 only), so the group digests of every
group that holds an operand unit change; no unit digest changes. No
baseline of scheme 3 is recorded since WP-163, so it shares the
number 3. The supervisor confirms that at the merge.

WP-144 (`Declared.existing` and `Declared.existing_local`, §3.4) adds
`existing: &'a [Digest]` and `existing_local: &'a [ExistingLocal]` to
`Options` (passed by every caller that walks under a non-empty rule
table: the verify job, `records`, `query.rs`, `spelling.rs`) and
`existing_use: slip_model::ExistingUse` to `Output` (section 34 of the
verify shard when non-empty). WP-223 (`Declared.existing_openings`, DECL
v6) adds `existing_openings: &'a [ExistingOpening]` to `Options` (and to
`records`, `query.rs`, `spelling.rs`), filtered per observer to entries
present as owned openings in that observer's own pre-image map shard
(FR1 WA1), covered by `rules_id` (`slip.rules.v5`) and `Binding.declared`.
`scheme` stays unchanged (at 3): the `existing` lists and
`existing_openings` are covered by `rules_id` (`slip.rules.v4` /
`slip.rules.v5`) and the `DECL`'s content id in the shard's `binding`,
the pre shard is walked under no rule, and when empty no byte changes.
The separate `ns_refs.rs` per-inclusion alignment (`:563` and `:580`) only moves a
whole reading toward a part or routes through the dependency view (zero
existing fixtures changed from a difference to equal).

WP-207 writes a sorted virtual-overrides list into every class's
definition (`RecordData` `members-virtual-overrides`, after `bases`, and
the empty form in the own unit of a class in the definition class,
`digest-kinds.md` §5.5, §11.9).
It changes the streams of classes and instantiated classes' `<definition>`
units, closing wrong equals where an instantiated class's virtual member
changes whether or what it overrides through a one-sided derived member
(WA-2). No baseline of scheme 3 is recorded since WP-156, so it shares
the number 3. The supervisor confirms that at the merge.

WP-126 reads `Ast::friend_form` (Kiln WP-3164) in `own_spelling::friend_name`
(turning previously indeterminate `spelling/friend-name` friends determinate,
and writing own `heads` and `requires` on resolved rows that carry them;
`NotCarried` from a module image stays indeterminate) and writes the unit
own-spelling list at the end of resolved and `default_argument` unit streams
(`demand::write_part`, closing wrong equals where a resolved `definition` or
`default_argument` unit pushed spelling facts such as `Fact::Chosen` or
`Fact::Found`; `spec/landed/digest/WP-126.md`). **Ruled: `scheme` stays 3:**
no baseline of scheme 3 has been recorded (`bench/baselines` dates from
WP-050), so WP-126 shares `scheme = 3`.

WP-191 (the Kiln pin `fd3b10ed0`) adds four rows: `ColdDeclData`
`decl_qualifier` (`unsupported`, WP-156 / WP-126), `TemplateTables`
`explicit_inst_qualifiers` (`unsupported`, WP-156 / WP-126), `DeclArena`
`decl_gen` (`out`, monotonic declaration generation counter invalidating
memoised substitution failures after new declarations, Kiln WP-3697), and
`CallExpr` `bits-member-syntax` (`out`, `location`,
`ExprFlags::MEMBER_SYNTAX`, read only by `Ast::begin_loc` /
`WrittenExtents`). No stream reads any of the four;
two Kiln fixes change outcomes on previously-defective cases — WP-3686
instantiates the friend definition in `rules/wp158/friend-two-classes-rev`
(closing the wrong-equal limit of §2.3) and WP-3697 clears
`ClassPartialAmbiguity` on a later explicit specialisation (moving
`subst-failed-class-partial-ambiguity-then-explicit-spec` from
indeterminate to equal). No existing determinate non-defective unit's
stream, key or tag changes (`spec/landed/digest-kinds/WP-191.md`);
`scheme` stays 3 (to be confirmed by the supervisor at the merge).

WP-211 closes the friend-head over-refusals left by WP-126's re-check d
(`spec/landed/digest/WP-211.md`): friend-head written-type operands belong to
the friend unit on both spellings (MF-A), instantiated friend class templates
normalise to `Walk::representative` on `FriendFormAnswer::None` (MF-B; dependent
member-type spec rows wait on Kiln K1), friend-head spans compare in
preprocessed translation-unit order `tu_path` (MF-C and mid-head `#include`),
and friend function templates in class templates whose qualifier names the
befriending class's innermost enclosing namespace (`home_namespace`, inline
namespaces not transparent) agree across unqualified and qualified spellings
when every other `lookup_local` entry in that namespace is a direct visible
`FunctionTemplate` and one matches by relative-depth signature including
trailing `requires` (Q4; non-template non-dependent friend functions wait on
Kiln's chaining asymmetry at `kiln_sema/src/decl.rs:5561` vs `:5620`). No
baseline of scheme 3 has been recorded since WP-050, so WP-211 shares
`scheme = 3`.

The Kiln pin move `fd3b10ed0` → `fba458ceb` (Kiln PRs #963–#994, PCH
`FORMAT_VERSION` 205, BMI `IMAGE_VERSION` 113) updates schema tables and
retires interims closed at the pin while keeping `scheme = 3`:
- **WP-106 K1/K2/CTAD retired (K9 retained):** Kiln WP-3735 (`typeof_unqual`
  strips `_Atomic` and address spaces), WP-3736 (dependent `typeof_unqual(T)`
  canonicalizes as `TypeOfOperand::Type` when `unqual` is set;
  `DependentBitInt` keeps written width as `ExprOperand::Expr` sugar), and
  WP-3710 (dependent CTAD placeholders canonicalize per template with
  `deduced == Some(QualType::DEPENDENT)`) retire `lost_sugar`, `refuse_k1_tu`,
  `unkept_args`, and `expr_profile`'s `ctad` workaround; `TypeOfOperand::Type`
  (when `unqual`) and `DeducedTemplateSpecialization.deduced` (as `bool`
  `dependent`) become `in`. WP-106 FR5's K9 refusal (`refuse_k9_tu`,
  `arena_holds_addr_space`) stays untouched.
- **WP-122 K1 tripwire retired & W1 un-pended:** Kiln WP-3733/WP-3737
  (`41741ec90`) emit `FriendForm` rows with `heads` for unqualified member
  friend class templates (read through `write_friend_heads_key`), retiring
  `KILN_K1_TRIPWIRE` and `KILN_K1_REFUSED` in `tests/reach.rs` (0 unaccounted
  nodes and 0 net refusals across all pair fixtures and both libstdc++ 14
  stdlib TUs). Kiln WP-3740 (#972) keeps each redeclared partial
  specialisation's own `PartialSpecInfo` and `args_as_written`, un-pending
  `differ/_/spelling-redecl-partial-spec-{args,requires}`.
- **WP-3743 narrows `TEMPLATE_HEAD`** (§2.4 above), making 4
  `operands-template-head-*` pairs, `operands-explicit-specialisation`, and
  all four R29 bad trees determinate while keeping `TEMPLATE_HEAD` gated on
  unrowed entries for the remaining 2-level member-template NTTP-type gap.
- **WP-3717 / WP-3775:** parenthesised `requires` spines and concept
  definitions emit no spurious `operator` written-ref entries, and
  non-overloadable operators / block-scope `extern` ADL suppression hold at
  the pin (`equal/_/wp3775-parenthesised-requires-spine`,
  `differ/_/wp3775-concept-def-parenthesised-spine`,
  `equal/_/wp3717-non-overloadable-operators`).
- **Known Kiln-vs-clang divergences at `fba458ceb`:**
  1. *Kiln 3711 part 2 (= WP-3738 & WP-3744, `4782dd2a3` / PR #973,
     `kiln/spec/sema-templates.md` §4.8):* constrained qualified friend
     function templates against unconstrained members (`[temp.over.link]/6`,
     `[dcl.meaning]/1`) and `[temp.friend]/5` member friend class template
     inner-head checks — Kiln and GCC reject mismatched constraints/heads
     across non-template, explicit-specialization, and dependent qualifiers,
     whereas clang 19 and 22 diverge (silently dropping or accepting
     template-scoped mismatches with `-Wunsupported-friend`).
  2. *Kiln WP-3736 (`34bc540c3` / PR #970, `kiln/spec/types.md` §5.3):*
     dependent `typeof_unqual(T*)` / `typeof_unqual(W<T>)` (concrete outer
     type over a dependent operand) — Kiln keeps every dependent
     `typeof_unqual` canonical over `canonical(T)`, whereas clang 19
     simplifies concrete-outer forms to `T*` / `W<T>`; conservative in Slip
     (at most a false difference, never a wrong equal:
     `differ/_/typeof-unqual-{pointer,class-template}`).
  3. *Open Kiln defect at `41741ec90` (`kiln_sema/src/templ/subst/decls.rs:2531-2556`,
     `Substituter::friend_head`):* instantiating a nested class template
     (`O<int>::S<long>`) whose enclosing-member friend class template carries
     a matching `requires`-clause or type-constraint spuriously fails head
     comparison (4 valid-C++20 `equal/_/wp126-*` pairs marked `# pending`).
  4. *Kiln WP-3706 (`OperLookups::by_stmt` on dependent `CXXForRangeStmt`):*
     Slip reads `OperLookups::by_stmt` into `CXXForRangeStmt`'s digest stream
     as `ref*sorted?` (closing the wrong-equal on definition-context operator
     changes: `differ/OperLookups/by_stmt`). When instantiated with an iterator
     whose namespace provides an ADL template `operator!=` alongside a
     definition-context `operator!=`, Kiln currently selects the
     definition-context overload (matching GCC 14) whereas clang 19 selects the
     ADL template (conservative in Slip: safe false-differ direction; reported
     to `kiln-helper`).

The Kiln pin move `fba458ceb` → `76435783a` (WP-218; the Kiln 1.4.0
release candidate, Kiln PRs #995–#1016, PCH `FORMAT_VERSION` 212, BMI
`IMAGE_VERSION` 116; then, in WP-218 merge round 2, `49015a109`, Kiln
`release/1.4` RC#3, which adds PRs #1017–#1019, #1025 and #1026 and PCH
213; the `v1.4.0` tag differs from it in docs only) updates schema tables, retires the workarounds the pin
closes and keeps `scheme = 3`
(`docs/wp/WP-218.md`; ledger `docs/requests/kiln-workarounds.md`):
- **Schema (Kiln WP-3784):** `TypeView::BitInt.width_expr` and
  `TypeView::Vector.size_expr` (the written width or count of a
  non-dependent type, sugar) are bound operands beside the folded value,
  which keeps L4's trigger T3 (§2.4); `ColdExprData::dtor_written_type` and
  `TemplateTables::explicit_inst_types` get census rows; a `new`'s
  `cast_written` (the type as written before a placeholder's deduction) is
  accounted and not written, its names site-9 entries under T4 (§2.4). A
  late-parsed `noexcept` of a member function now holds its own written
  references (`claim_written_refs`), so a destructor's `noexcept` names are
  no longer a site-9 duplicate on its class (`operands/_/operands-deferred-names`),
  and a friend's is the friend's unit's (`differ/_/operands-unread-a2-c14`).
- **K6 and K-e1 retired (Kiln WP-3794):** `explicit(bool)` rows of
  synthesized guides and explicit specialisations are recorded and the
  explicit-specifier evaluated, so `walk::refuse_k6_tu`, `holds_k6` and the
  slip_kiln site lists are gone; the `k6-tu-*` pairs differ as clang
  reads them, except `k6-tu-static-member-template`, whose side A clang
  19 reads otherwise (Kiln types a reference to a variable template
  specialization with the bare CTAD placeholder; ledger row 80, and the
  TU refused for it, `kiln/var-template-ctad-undeduced`, WP-218 fix round
  1), and a specialisation of a guide
  Kiln synthesized, a unit no `Ref` names, is `<order>`'s (§2.4, "A
  specialisation's own rows"). K-f1 (an in-class explicit specialisation,
  CWG727) is fixed by the same Kiln change in a non-template class and in
  the out-of-class `template <> template <>` form (`slip_kiln --test
  written_operators wp218_kf1_*`), so ledger row 4 is retired; **in a
  class template it is not** (WP-218 review WA-1): the specialisation is a
  plain constructor with no explicit-specifier, a wrong answer no Kiln
  record lets Slip refuse (ledger row 79; pending pairs
  `differ/_/kf1-class-template-cwg727` and `-nondep`).
- **K9 retired (Kiln WP-3800):** deduction from an address-space lvalue
  drops the address space, so `walk::refuse_k9_tu` and
  `arena_holds_addr_space` are gone and the K9-moved fixtures are restored
  to `differ` (with pairs whose side B writes the old misreading).
- **Friends (Kiln WP-3781, WP-3782, WP-3799, WP-3806, WP-3825):** a
  qualified friend into a namespace with an inline namespace binds the
  first-declared entity, as clang (K-b), and a qualified friend no longer
  searches namespaces a using-directive nominates (K-d: the qualified side
  of WP-211's pair is now an error, so the pair is the indeterminate test
  `indeterminate/_/wp211-q4-using-directive-ill-formed`): ledger
  rows 7 (`resolved_friend_has_inline_ns`) and 33 are retired, and two WB1
  pins are equal. Friend head references come from `Ast::friend_head_refs`
  (the determinism test's `KILN_FRIEND_HEAD` exemptions are gone), and the
  four `equal/_/wp126-*` pairs pending on `Substituter::friend_head` parse.
  **New divergence, ledger row 77:** Kiln WP-3781 leaves an unqualified
  friend class template of a class template unlinked at the pattern (as
  clang) and records no declaration it redeclares there; Slip keys it in
  its class (`keys.rs` `friend_class`) and fails closed: 28 pairs that
  were equal now differ, as do the class-template parts of two operands
  tests (split out as `differ/_/wp126-fr3-friend-head-names-met-tmpl` and
  `differ/_/wp211-d4-head-dependent-decltype-unqualified`) and the rules
  case `kinds/class_template-first-declared-as-friend-in-class-template`
  (KR18 item 2).
- **Operators (Kiln WP-3789, WP-3790, WP-3791, WP-3805):** the ADL sets of
  operator rows are of the unconverted operands, member-operator and
  `co_await` rows carry theirs, and a pattern's `co_await` / `co_yield` of
  a non-overloadable operand has its definition-context set (ledger row 1
  and its gate removed by WP-218 fix round 1, §8.1). The `->*` fold's set is still dropped
  (Kiln WP-3842, ledger row 2). In `slip_kiln`'s operator walk the sets of
  WP-191 K1, K2 and K3 are now `Known` where the walk agrees, a
  specialisation's `explicit(expr)` rows (K5) are reported
  `operator/unwalked-spec-row` (the walk has no instantiated specifier to
  check them against); `operator/explicit-spec-no-row` is gone (WP-218
  fix round 1: it fired for no shape). **Ledger row 78** (deleted): until Kiln
  WP-4189 a condition made non-dependent while Kiln synthesizes an alias
  template's guide had no row at all, so the walk had no entry (open), and
  the digest was indeterminate only through an unrelated template-head
  cause on the alias guide's operands (WP-218 review SF-2), later through
  WP-231's `<order>` guard G1 (deleted with the row at WP-231's merge
  round). Since WP-4189 (pin
  `7454308ac`, WP-270) Kiln records the resolved lookup on the written
  alias template (Kiln `spec/ast.md` §18.9.2): the walk reports it
  `operator/unwalked-spec-row` (fails closed), and the digest reads it in
  the alias template's `<operands>`, which differs across a rebinding of
  `==` as clang's call does (`differ/_/wp218-r78-alias`: `derived-changed
  GA2::<operands>`).
- **Non-type parameters (Kiln WP-3799):** a parameter's top-level cv is
  dropped (`[temp.param]/6`) with the sugar of a `const` type, so
  `decltype(K)` of a `constexpr` K writes K as a site-9 entry, not a site-1
  operand (`operands/_/wp218-nttp-decltype-const-site9`).
- **Known Kiln-vs-clang divergences at `76435783a`:** ledger row 77 above
  (fails closed); the `->*` fold (WP-3842, fails closed); K-f1 in a class
  template (ledger row 79, a wrong answer no record lets Slip refuse;
  WP-218 fix round 1); a reference to a variable template specialization
  typed with the bare CTAD placeholder (ledger row 80: the TU is
  indeterminate, `kiln/var-template-ctad-undeduced`, `walk.rs`
  `refuse_var_ctad_tu`); a dependent class template argument deduction in
  a new-expression of a pattern (`new H2(t)`, `new H2{t}`) recorded with
  an undeduced, not a dependent, placeholder, so a call around it binds at
  the definition (ledger row 81, WP-218 fix round 3: the TU is
  indeterminate, `kiln/new-ctad-undeduced`, the same function; it also
  refuses `new TT(i)` through a template template parameter, which Kiln
  binds right); and items 1, 2 and 4 of the `fba458ceb` list. Ledger row 78 (deleted) was a gap in
  Kiln's record, not a divergence.

WP-214 reads `TemplateTables` `pattern_mem_inits` (Kiln WP-3026,
WP-3200): every constructor's stream writes, after `ColdDeclData`
`ctor_inits`, the presence byte of the record and, for a constructor
definition in a template, the record (`digest-kinds.md` §9.5). Every
constructor unit's digest changes by that byte; a pattern constructor
that was indeterminate (`kiln/pattern-mem-initializers`, retired) is
determinate. No comparison goes from a difference to equal: the units
that change were indeterminate, or change on both sides alike.
No baseline of scheme 3 has been recorded since WP-050, so WP-214
shares `scheme = 3` (to be confirmed by the supervisor at the merge).

WP-219 part 1 (`023cdb92a`) and WP-230 also change entity keys: C-linkage
entities are keyed by Kiln's `Ast::language_linkage(e) == LanguageLinkage::C`
(with `info(kind).c_linkage && !is_decomposition(e)`), moving structured-binding
holders in `extern "C"` blocks back under their enclosing namespace and moving
unnamed-namespace `extern "C"`, friend-in-`extern "C"`-class, block-scope
`extern`, `const` array, `const volatile`, `inline const`, and
`__attribute__((internal_linkage))` declarations to match clang 19's linkage.
`scheme` stays `3` for the same reason: no scheme-3 baseline has ever been
recorded since WP-050, so no recorded pre-image can collide across the change.

WP-238 (FD-1, design 232r §2.3 & §6.4) writes a friend-form row by referent
(`own_spelling::friend_name` and `write_unresolved_friend_form`): an unresolved
`FriendFormKind::Specialization` row writes only the type components of its
qualifier (not whether a qualifier is written, its namespace components, or
`GLOBAL`), while every other unresolved `FriendFormKind` writes its canonical
qualifier; a resolved row reads `qualifier` and `args` into own-spelling and
does not write `found` (design 232r §2.3: target selection already happened);
and `operands::friend_form` gates pure-namespace qualifier skipping to
`Specialization` rows. `scheme` stays `3` for the same reason.

WP-261 (`docs/design/notes/261-view-attributes.md`) writes a namespace's
attributes by class (`spec/digest-kinds.md` §10.1, "A namespace"), so
every namespace unit's bytes change (the empty form included), and it
closes a wrong equal: an `abi_tag` moved from a reopening of an inline
namespace to its first opening changes mangling and compared equal
(`wrong-images/wp261/w03-abi-tag-first`). By the rule above that would
move the number if a baseline of scheme 3 were recorded; none is
(`bench/baselines` dates from WP-050), so WP-261 shares `scheme = 3`.

WP-267 moves `scheme` to **4**: the first table stage of
`spec/landed/digest/WP-153.md` always takes a new number (its ruling
§13.1 item 1), and every digest of scheme 4 is made with Kiln's
substitution keys on (§2.5). A digest of scheme 3 has no substitution
unit and must not meet one of scheme 4.

WP-315 compares the written qualifier of an out-of-line member of a
partial specialisation when its canonical arguments contain a converted
value (`spec/digest-kinds.md` §4.4 rule 12). The qualifier preserves the
written expression and its binding. No baseline of scheme 4 is recorded,
so WP-315 retains that scheme.

WP-318 compares the complete failed partial match (§2.5) and adds unit
flag bit 3 so verify reports a missing attempt. No baseline of scheme 4
is recorded, so WP-318 retains that scheme.

WP-332 extends the WP-318 stream to failed alias and default argument
substitutions and to deduction attempts (§2.5). No baseline of scheme 4
is recorded, so WP-332 retains that scheme.

WP-325 reads the destroyed type as written of a destructor call (Kiln
WP-4668). The ordinary stream continues to compare the selected destructor.
Rule 11 reads the type's expression operands, which Kiln records with
written references on and off. The written type name's tilde `Type` row
is compared at operand site 9. No baseline of scheme 4 is recorded, so
WP-325 retains that scheme.

WP-326 writes Kiln's ABI participation and semantic ADL openness as
separate call flags (`spec/digest-kinds.md` §7). A call in an assertion
can keep its content key across a binding-preserving respelling when
Kiln reports no ADL candidates. A qualification that suppresses ADL for an
instantiation-dependent call remains a semantic difference: the row is `changed`, and
the most that step 2r does is to mark it (§8.1, WP-973). No scheme-4
baseline is recorded, so WP-326 retains scheme 4.

WP-340 writes that ADL flag from Kiln's per-call
`Ast::call_lookup_deferred_to_instantiation` (Kiln `spec/ast.md` §20.1,
WP-4734) instead of combining instantiation dependence with
`kiln_abi::call_spelling_is_adl_open`. A call whose arguments are at most
value-dependent binds at template definition and no longer differs when
qualified. A call whose argument names a member through a class with a
dependent base is deferred, as in Clang 19 (Kiln WP-4785,
`docs/wp/WP-340.md`). No scheme-4 baseline is recorded, so WP-340
retains scheme 4.

WP-313 changes substitution streams to form 5 (267r2 §4). No baseline
of scheme 4 is recorded, so `scheme` stays **4** under the rule above.

WP-327 uses Kiln's recorded prototype parameter text owner to place
site-9 entries under their declaration (§2.4). No baseline of scheme 4
is recorded, so WP-327 retains that scheme.

WP-336 reads the instantiation-dependent type written in a
conversion-function-id from Kiln WP-4704's `conv_written_type` record.
No baseline of scheme 4 is recorded, so WP-336 retains that scheme.

A failed attempt's ADL set is written one entry per mapped scope
(§2.5). A set whose namespaces map to distinct keys writes the same bytes
as before. No baseline of scheme 4 is recorded, so the change retains
that scheme.

WP-475 changes the discriminator of a content-keyed unit with operands
(§3.3). A class that writes the key of such a member also changes its
digest. No baseline of scheme 4 is recorded, so WP-475 retains scheme 4.

WP-631 adds the unit of a friend that an instantiation defines (§2.1a) and
flag bit 4, and moves `scheme` to **5**. It closes a wrong equal: two
images that differ only in where the friend is defined compared equal. An
image recorded under scheme 4 does not say whether it has such a friend,
and a reader must not take that for "none", so it refuses the older number
and the image is digested again. No stream and no other unit's key
changes: an image without such a friend has the group and `tu` digests it
had.

WP-609 sets the mark *emitted unreferenced* on more definitions (rules 6 and
7 below, and a unit in a collision), and moves `scheme` to **6**. No digest
covers the mark, and no stream, key or digest changes. A reader rejects an
image for a marked definition that stands in one image only. A store recorded
under scheme 5 has the mark on fewer of them and does not say so, so a reader
refuses the older number and the image is digested again.

WP-611 moves `scheme` to **8** (7 is taken by a change made beside it, so that
no two share a number). A body in no unit makes `<order>`
indeterminate (§2.2), the operand units that hold a lambda have its body, and
`definition` writes the initialiser of a variable that is written in source and
has no pattern (`spec/digest-kinds.md` §11.9). The number changes although no
baseline is recorded, because a store of an older scheme does not say that a
body of its image is in no unit. Where that body is in the image before only,
the digests of such a store are those of the image after under this scheme, and
verify accepted a changed value over them. It parses the image before again
only where the digests differ, so guard R2 ([verify](verify.md) §5.3) did not
see it (`slip_cli` `verify::wp611_an_older_store_is_refused`).

WP-783 moves `scheme` to **15** (the numbers between are taken by changes made
beside it). No stream, key or digest of an image under the empty table changes.
What changes is which declarations a run owns ([verify](verify.md) §2.1: a
using-declaration at namespace scope that a read-only macro writes), and with it
the owned lists that `slip parse --owned` stores ([model](model.md) §8.11). A
list made before lacks the using-declarations of such a macro in a namespace
that the image holds already, and does not say so. `slip declare` reads the list
for an `enumerate` line, so with the older list a right image was not verified.
The list carries `scheme`, and a reader refuses the older number
(`slip_cli` `enumerate::wp783_an_older_store_is_refused`).

WP-772 moves `scheme` to **17** (16 was left to a change made beside it, which then took 18).
The reflection of a type or of an entity is written (`spec/digest-kinds.md`
§10.8), as a constant and as an expression, with the names of local entities in
it (§4.3 "Names a program reads"). A key that holds one has no cause any more,
and other bytes. An older store has the unit marked instead, so nothing in it
can be compared with an image of this scheme.

WP-652 numbers and writes a class that an elaborated type specifier first
declares in a block or in the noexcept-specifier of a member function
(`spec/digest-kinds.md` §6 "Placed classes") and moves
`scheme` to **18**. The function that holds such a class was indeterminate, or
had the class numbered at a later declaration, or missed it (in C). A store that
says so must not meet one that does not. No byte changes for a function without
such a class.

WP-802 moves `scheme` to **21** (the numbers between are taken by changes made
beside it), because the front end records more and the digest writes it
(`spec/digest-kinds.md`): what the element count of an expansion statement was
computed from (`ExpansionData`), whether a functional cast `T{y}` keeps its
element as the object itself, and the alignment that an `alignof` keeps. So the
digest of every such expression and statement changes. The operators that the
loops over a range argument of a metafunction selected are the new resolved
property 9 (`spec/digest-kinds.md` §11.1).

WP-713 moves `scheme` to **22** (the numbers between are taken by changes
made beside it). No stream, key or table row changes, and no digest: a
shard now names the front end's symbols of its image (`spec/model.md` §8,
section 57), and a store without them must not be read as one in which no
symbol changed.

WP-799 moves `scheme` to **23**. No stream, key or table row changes, and no
digest: a verify shard of a run with ladders now names the rows that differ and
their places (`spec/model.md` §8.15, section 56), and an older store, which has
none, must not be read as one that says so of the same observer.

WP-876 moves `scheme` to **24**. No strict digest changes. The relaxed stream of a
unit with a dependent range-for has a site byte before the operator list (§8.1), so
its `relaxed` and `frame` are not those of an older store.

WP-877 moves `scheme` to **25** (24 is taken by a change made beside it). No strict
stream, key or table row changes, and no strict digest. The relaxed digest of
every class does (§8.1, "Member sites"), and a row of section 56 says whether it is
an assertion (`spec/model.md` §8.15).

Scheme **26** combines the statement sites of WP-876 with the member sites and
assertion rows of WP-877. Stores written with either earlier scheme are distinct.

WP-1054 moves `scheme` to **27**. No strict stream, key or table row changes. Which
declarations are owned does (`spec/verify.md` §2.1: a class that a read-only list
declares in an owned opening), so the owned lists of an older store lack them.

WP-1075 moves `scheme` to **28**. No strict stream, key or table row changes. Which
declarations are owned does (`spec/verify.md` §2.1: one that a read-only macro writes in an
owned opening and that is local to its translation unit), so the owned lists of an older
store lack them.

WP-1078 moves `scheme` to **34** (the numbers between are left to changes made beside
it). No stream, key or table row changes. The written range of a token directly after a
line splice starts at the token and not at the splice, so the places in an older store
are not those of this one.

WP-1130 moves `scheme` to **35**. The value of an array has its type in another form
(`digest-kinds.md` §1.7, `array_value`), so its unit and every unit that writes it has
another digest than in an older store.

WP-1144 moves `scheme` to **36**. No strict stream, key or table row changes. The front
end's outcome digest no longer writes where an `asm` statement is
(`spec/landed/migrate/WP-984.md` §1), so what an older store says of a function with such a
statement does not compare with an answer of this one.

WP-1151 moves `scheme` to **37**. No stream, key or table row changes. The front end
resolves a pointer that it loads from a constant array when it is loaded, so the value of an
initializer that reads a later object through such an array can be another one than in an
older store.

WP-1153 moves `scheme` to **38**. No stream, key or table row changes. The front end leaves
the initializer of an object whose address is stored directly in a constant aggregate until
a read needs its value, so some initializers are evaluated later than before. That no value
can differ by it is not known, so an older store is not read as equal.

**The mark** (`crates/slip_digest/src/emitted.rs`). A unit is marked by
either of two ways; the mark is their union.

**In place.** A unit is marked when its own stream writes in place, in
the full walk, the definition of a function with the attribute
`constructor`, `destructor` or `used` or with an assembler label (rule 6): a member of a local type written
where the type is declared (a local class's member function, at any
depth, also inside a lambda's body; a closure type's call operator), the
function itself in a dependent context or not. That holds whatever the
unit's kind: an entity's own unit, a resolved unit `definition`, a
`default_argument` unit (the initialiser of a field an instantiation
made), a content-keyed unit; except a unit whose entity is a template, a
template's pattern, a partial specialisation or in a dependent context,
which is never marked. The walk records the function in the state of the
unit being written (§4.3), which a key, a content digest, a candidate
stream (§2.2) and any other stream written with a fresh unit state put
aside and restore with the rest; nothing is recorded while an owner is
numbered (§4.3), inside a key, a type digest or a profile, or in a stream
whose local state is put aside. So the initialiser of a variable, of a
static data member or of a field, and the body of a function, mark the
unit that holds them, wherever the lambda in them is.

**By entity.** The entities read are the variables (`DeclKind::Var`) and
functions that are not local (a block-scope `extern` declaration is the
namespace's) and not a template's pattern, a partial specialisation or in
a dependent context. The unit marked is the entity's resolved unit
`definition` when there is one, else its own unit when the entity is
defined. One is marked when any of these holds:

1. It, or its defining declaration, has the attribute `used`.
2. Its body or initialiser declares, at any depth, a function with the
   attribute `constructor`, `destructor` or `used` or with an assembler
   label (rule 6): a member function of
   a local class (also nested, also inside a lambda's body), or a
   lambda's call operator (Kiln accepts `[]() __attribute__((used)) {}`
   and puts the attribute on the call operator). The declaration's
   enclosing declarations are climbed through `ctx`; a closure type also
   counts the variable its name is prefixed by
   (`LambdaMangling::context`). A static local with `used` does not mark
   its function: clang emits it only where the function is emitted.
3. It is a function with `constructor` or `destructor`.
4. It is a variable whose type, through arrays and references, is a class
   whose definition is missing or whose destructor is not trivial
   (`DefinitionBits::TRIVIAL_DTOR`), or a chain of more than 256 such
   steps.
5. It is a variable that is not **constant-initialised**. It is when one
   of these holds: the program demands a constant, and the evaluated state
   (`VarData::eval`, read in definition mode over every declaration) is
   `Value`; no declaration has
   an initialiser and its type is not a class, or is a class, or an array
   of one, whose default constructor is trivial (`TRIVIAL_DEFAULT_CTOR`
   set and `NONTRIVIAL_DEFAULT_CTOR` clear); its initialiser is the call
   of a trivial constructor with no argument
   (`Ast::is_trivial_default_construction`: Kiln's form of `K k;`); or
   its type is arithmetic, enumeration, pointer or reference and its
   initialiser is **plainly constant**. The program demands a constant of a
   variable that is `constexpr` or `constinit` on any declaration, and of a
   `const` static data member of integral or enumeration type that is
   initialised in its class and not inline
   (`start_up::demands_constant`). For any other variable a `Value` is what
   the front end's own evaluation gives (Kiln WP-5584 records it for each
   variable of static storage), and not what the compiler of the database
   does: g++ gives up a loop of more than 262144 turns and runs the
   initialiser at start-up (WP-903).
6. It has an assembler label (`ASM_LABEL`; WP-609): a declaration of
   another name, here or in another unit, may have the same label, and so
   refer to it. A member function of a local class has no unit of its own:
   there the label marks the unit around it, in place and by rule 2, as the
   three attributes do. A declaration at block scope with a label marks only
   where the front end has a definition of that function: else it names one
   that is elsewhere. With one of the attributes it marks without that. The
   definition inherits the attribute, also where a friend declaration comes
   between the two or is the definition: the front end joins the two since
   Kiln WP-5751. That is a mark too many where no definition inherits
   it: the function is defined in another unit or nowhere, or by a friend
   declaration of a class template.
7. It is a function defined by a friend declaration that instantiating a
   class made (its lexical context is an implicitly instantiated class and
   its semantic context is not), and one of its declarations is not such a
   declaration; or a specialisation of a function template of which that
   holds (WP-609). A call of it is the same in an image that does not
   instantiate the class, and there refers to nothing or to another
   definition. The front end's redeclaration chain decides, never a name.
   An ordinary hidden friend has no declaration outside its class and is
   not marked: nothing can call it where the class is not instantiated. A
   declaration in another unit alone needs no mark: a friend defined in a
   class is inline, so the unit that makes it emits it only where that
   unit itself refers to it.

A unit in a **collision** (§3.4) is marked whatever its entity is
(WP-609). Several entities have its key, so which declarations are one
entity is not known, and rule 7 cannot be decided.

Thread-local variables follow the same rules as variables of static
storage duration.

A **plainly constant** initialiser is one of this grammar, read on Kiln's
expression nodes; anything else is not (a call, a read of a variable's
value, a binary or conditional operator, a temporary, a cast written in
the source, a member access, a compound literal), nor is a tree of more
than 64 nodes:

```text
plain   := literal | enumerator | sizeof | address
         | ( plain )                        ParenExpr
         | { } | { plain }                  InitListExpr, at most one element
         | + plain | - plain                UnaryOperator Plus, Minus
         | conversion of plain              ImplicitCastExpr: IntegralCast,
                                            IntegralToFloating, FloatingToIntegral,
                                            FloatingCast, IntegralToBoolean,
                                            FloatingToBoolean, BooleanToSignedIntegral,
                                            NullToPointer, NoOp
literal := IntegerLiteral | FloatingLiteral | CharacterLiteral
         | CXXBoolLiteralExpr | CXXNullPtrLiteralExpr | GNUNullExpr | StringLiteral
enumerator := DeclRefExpr naming an EnumConstant
sizeof  := UnaryExprOrTypeTraitExpr: sizeof, alignof, __alignof
address := & designator                     UnaryOperator AddrOf
         | decay of designator              ImplicitCastExpr ArrayToPointerDecay,
                                            FunctionToPointerDecay
         | designator                       a DeclRefExpr bound as it is: see below
designator := ( designator ) | StringLiteral
         | DeclRefExpr naming a function
         | DeclRefExpr naming a variable (DeclKind::Var) that is not
           thread-local, not of reference type, and of static storage
           duration (not local, or a static local)
```

A bare designator (a `DeclRefExpr` that names no enumerator) is `plain`
only where it is bound as it is: the declared type is a reference, and the
`DeclRefExpr` is the root of the initialiser or is reached from the root
through parentheses, lists of one element and `NoOp` conversions alone.
Anywhere else (under a sign, under another conversion, or for a declared
type that is not a reference) a `DeclRefExpr` is an enumerator or the
initialiser is not plain. The grammar does not rest on Kiln placing an
lvalue-to-rvalue conversion on a read. `designator` reads the declaration
kind `DeclKind::Var` exactly: a binding, a parameter or a declaration of
any other kind is refused.

**What neither way placed.** The counter `digest.emitted.unplaced` (§12)
is the number of local functions that are not in a dependent context,
have a definition and have `constructor`, `destructor` or `used` or an
assembler label, which neither way placed: the first did not meet them in a unit's own stream,
and no declaration around them (rule 2's climb) is one the second way
marked an entity for. It is zero over every fixture; a shape that makes
it non-zero is a mark too few the walk can see, and is listed in
`spec/landed/verify/WP-155.md`.

The mark does not see every way to observe a one-sided instantiation
(WP-609). Two are open because no fact of the program ties them to the
entity: a declaration whose assembler label spells the mangled name of an
entity that has no label itself, and the order in which the dynamic
initialisers of implicitly instantiated specialisations run, which the
standard leaves open ([basic.start.dynamic]: their initialisation is
unordered). Two more are known wrong, and `verify` accepts an image that
changes what the program does:

- a variable that takes an assembler label, or a variable or a function that
  takes a section, from a declaration at block scope in a function that one
  image alone instantiates. The definition is in both images, and in one of
  them under another name or in another section. Rule 2 reads the local
  functions only, and no rule reads a section;
- a `const` static data member of integral or enumeration type that is
  initialised in its class by something that g++ computes at start-up. The
  program must give a constant there ([class.static.data]), so rule 5 takes
  the front end's value; g++ does not enforce that.

`definitions_without_a_row.rs` of the tests of `migrate run` pins the first,
`static_init_5584.rs` the second. No rule is to be added here for the first:
WP-711 compares the definitions that both images make, by name, section and
kind.

A mark too many is a finding too many; a mark too few a wrong `verified`.
The marks too many that remain are listed in `spec/landed/verify/WP-155.md`
§1 (a class initialised by a constexpr constructor is the known one: the
front end finds its value, but the program does not demand a constant).

- A declared unit belongs to the group of the file that holds the entity's
  first declaration in the translation unit that has a location (below). A derived unit belongs to the
  derived group of the file that holds the first declaration of what it
  derives from (the template, the class, the function). The single `tu`
  group holds the order unit and every namespace: a namespace is reopened
  wherever its members are, and which file opens it first is not a fact
  about it. A namespace's unit in a view that is not its own (§3.4,
  WP-140) is there too, beside its own unit. Builtins are in the derived
  group with the empty path.
- The file of a declaration is the file of its location, or of the
  outermost macro expansion that produced it. A **subject path** is the real
  path of that file, with the root of a post-image mapped back to the root
  of the subject, so that the same file has the same group before and
  after.
- The walk is given the subject path of a buffer by its caller (`Input`
  `subject_path`) and does not compute one. What a caller answers for a
  buffer that is not a file read from disk is the caller's rule and is
  stated where the caller is: the map task gives a buffer the front end
  made (`<built-in>`, the command line's macros) its name in the source
  manager and refuses any other buffer that is not one of the shard's
  inputs (`spec/model.md` §8.5 "Subject paths"); the snippet runner of
  the tests gives the snippet's path.
- A declaration Kiln makes with **no location** (an implicit global
  `operator new`, `__int128_t`, an implicit `std::align_val_t`) has no
  file. The **origin file** of a unit is the file of its origin
  declaration if that has a location, else of the first declaration of
  its chain, in chain order (earliest first), that has one: a
  redeclaration in source (`<new>`'s `operator new`) puts the entity in
  that file's group. The declaration without a location stays in the
  chain and is read like any other; only the file is taken elsewhere.
  An entity no declaration of which has a location is derived (§2.2), so
  no declared unit has the empty path. Should the walk find none all the
  same, the unit is written in the derived group with the empty path and
  is indeterminate, `Unaccounted("unit/file")`; a shard holding a
  declared group with the empty path still breaks `spec/model.md` §8.2
  and is refused where it is written (`spec/model.md` §8.5).
- Two units of one group with the same key and digest are one unit.
- **Detail** is a parameter of the walk: `none` (no `units` lists), `all`,
  a list of groups by `(class, file)`, or `differing` from a list of
  `GroupSum`s (every group whose sum is not in that list, and every group
  that has an indeterminate unit; this is what a verify job asks for,
  `verify.md` §4.1, §5). The group digests and `tu` are the same whatever
  the detail.
- `indeterminate` is in the sum, although the group's digest already
  covers every flag, so that a reader of sums alone knows which groups
  hold a unit that verification must report (`verify.md` §4.1).

Equal `tu` digests mean equal unit sets. Unequal ones are narrowed to the
groups that differ and the groups with an indeterminate unit, whose unit
lists (asked for with detail, by parsing
again if the shard does not have them) are compared unit by unit. Groups
are an index, not a rule: verification's definition is always the
comparison of unit sets (`verify.md`).

## 12. Counters

| Counter | Meaning |
|---|---|
| `digest.units` | units, declared and derived |
| `digest.units.derived` | derived units |
| `digest.units.derived.emitted` | derived units marked emitted unreferenced (§11, WP-155) |
| `digest.emitted.unplaced` | local functions that have a definition and `constructor`, `destructor` or `used` that neither way of the mark placed (§11, "What neither way placed"); always present, 0 over every fixture |
| `digest.instantiated.unheld` | function bodies, default arguments and default member initialisers Kiln instantiated that no unit's stream holds (§2.2 "Every instantiation has a unit", WP-158); always present, 0 over every fixture |
| `digest.bodies.unheld` | bodies the front end holds that no unit's stream wrote (§2.2 "Every body is in at least one unit", WP-611), but for the next row's; always present, pinned for every fixture (`tests/common`, `BODIES`) |
| `digest.bodies.unnumbered` | those inside a local type that has no number (§2.2, §4.3); always present |
| `digest.bodies.twice` | bodies written more often than declarations hold them (§2.2 names the shapes); always present, pinned for every fixture (`tests/common`, `BODIES`) |
| `digest.invalid.unmarked` | declarations carrying `DeclFlags::INVALID` without Kiln's `subst_failed` mark (§8, §10, WP-136); always present, 0 in every observer with no error diagnostic (a non-zero count on either the post-image or the pre-image of an accepted `ok` observer — via `digest.invalid.unmarked`, `verify.invalid.unmarked.pre`, or an `unchanged` map shard — is reported as a defect line in the run's report, `verify.md` §7.1, without panicking) |
| `digest.groups` | groups |
| `digest.indeterminate` | indeterminate units |
| `digest.collisions` | keys shared by different entities; a key shared only by parts is counted unless every two of its parts are parts of two different owners whose shared key collides (§3.4) |
| `digest.bytes` | bytes of unit, type and key streams hashed |
| `digest.indeterminate.<cause>` | indeterminate keys whose first cause is of this kind: `error`, `unsupported`, `unaccounted`, `collision`, `undeclared_local`, `visibility_by_use`, and `pending` while the walk has areas not yet written. Present only when not 0 |
| `digest.indeterminate.pending.<area>` | of the `pending` ones, by area. Goes with `Cause::Pending` |
| `digest.substitution.keys`, `.keys.<kind>` | keys from Kiln's substitution table (§2.5), by kind (`partial_match`, `satisfaction`, `default_arg`, `alias`, `deduction`, `nttp_type`, `base_clause`, `var_init`, `constexpr_body`). Present only when not 0, as each `digest.substitution` counter |
| `digest.substitution.units`, `.units.<kind>` | substitution units written |
| `digest.substitution.unread.<kind>` | committed keys this reader does not handle: a completed `deduction` |
| `digest.substitution.unkeyed.<kind>` | rows marked as reached without a key scope, by kind (`alias`, `default_arg`, `satisfaction`, `nttp_type`). One `substitution/unkeyed` sentinel per marked kind |
| `digest.substitution.empty` | substitution units whose root bound nothing |
| `digest.substitution.local` | keys of a local template, not written (WP-153 §6.4) |
| `digest.substitution.sentinels` | sentinel units (§2.5 "What fails closed") |
| `digest.substitution.rows` and `.rows.role.<role>` | keyed rows written, and the same rows by Kiln role |
| `digest.substitution.rows.expanded`, `.rows.dependent`, `.rows.builtin` | alias-expansion, dependent and built-in rows |
| `digest.substitution.row_namespace` | units refused for a row whose entity is a namespace (`substitution/row-namespace`) |
| `digest.substitution.row_miss`, `.head_operand`, `.folded` | units with each refusal in §2.5 |
| `digest.substitution.unaccounted` | units whose own or delegated account fails the completeness check |
| `digest.substitution.unaccounted.none` | of those, units whose own account is absent |
| `digest.substitution.edges`, `.edges.key.<kind>`, `.edges.trivial.<kind>`, `.edges.unlinked.<kind>` | deduplicated delegation edges, overall and by target kind and tag |
| `digest.substitution.account_disagree` | units with a zero own account and a direct edge with neither a committed key nor a trivial-target proof |
| `digest.operands.units` | operand units (§2.4, WP-156). Present only when not 0, as each `digest.operands` counter |
| `digest.operands.site.<n>` | written operands of site `n` (1, 2, 3, 4, 6, 8; §2.4), nested ones included; site 9, the written names no stream walked (§2.4 site 9) |
| `digest.operands.unreferenced` | operands of sites 1, 2, 4 and 6 not written because their walk wrote no reference (§2.4 "What is written") |
| `digest.operands.dependent` | instantiation-dependent operands, not written |
| `digest.operands.deduced` | variables declared with a placeholder, whose type is not read (§2.4) |
| `digest.operands.unkept` | entries that are indeterminate for a named cause (site 0: §2.4 "Named limits that fail closed") |
| `digest.operands.names.unclaimed` | written-reference entries that take part and that no unit decided (§2.4 "Conservation"); always written, 0 on every fixture of the digest's tests; not 0 makes `<order>`'s operand unit indeterminate (`operands/unclaimed-name`) |
| `digest.operands.names.undemanded` | entries deferred to a part that was never written (§2.4 "Conservation"), no cause |
| `digest.operands.names.spec` | site-9 entries that are a specialisation's own rows (Kiln §18.9; §2.4 "A specialisation's own rows"), whatever the reason they are written |
| `digest.operands.names.self_contained` | site-9 entries not written because their entity is a local declared in the same unwalked expression (§2.4 "Named limits that fail closed") |
| `digest.operands.names.unmet`, `digest.operands.names.trigger.<t>` | site-9 entries by why they are written: a name a join takes that no stream met (L3), or a name a trigger covers (`t1`, `t1b`, `t2`, `t3`, `t4`, `t5`; `<order>`'s are `t1`); `digest.operands.names.unjoined` and `unjoined.<role>.<holder>`: a specialisation's own row no join takes and no trigger covers (WP-156 fix round 6) |
| `digest.operands.names.role.<role>`, `digest.operands.names.holder.<kind>` | site-9 entries by the entry's role and by its holder's declaration kind (`none`: no holder), each as a word (`ud_suffix`, `cxx_record`) |
| `digest.operands.names.unmet.<role>.<kind>` | the unmet site-9 entries by role and holder kind: the shapes of the names no stream walks, for the corpus run |
| `digest.cause.<cause>.<word>` | for the causes that carry a text (`unsupported`, `unaccounted`): indeterminate keys whose first cause has this text. The word's form and the function that makes it (`slip_digest::map::cause_word`) are `spec/model.md` §8.5 |
| `digest.causes.<cause>`, `digest.causes.<cause>.<word>`, `digest.causes.pending.<area>` | indeterminate keys that have this cause among their causes, first or not (§10 "Every cause is kept", WP-341): `.<word>` for a cause with a text, as `digest.cause.*`; `.<area>` for `pending`; the bare name for the others (`error`, `collision`, `undeclared_local`, `visibility_by_use`). A key counts once per counter. `slip_digest::map::every_cause_name` makes the name |
| `digest.relax.sites.sets`, `.strings`, `.not_admitted`, `.statements`, `.stmt_not_admitted`, `.stmt_not_admitted.<why>`, `digest.relax.no_tables`, `digest.relax.no_tables.<cause>` | relaxed-pair walk counts (§8.1, WP-187, WP-189, WP-876): set sites admitted, string sites admitted, candidates refused by the site predicate or S6/join checks, operator lists of a range-for admitted, those not admitted with the breakdown (`excluded`, `origin`, `list`, `rows`, `reference`), candidates kept strict because a required recording input was absent, and the per-cause breakdown (`written_refs`, `pattern_nodes`, `spec_rows`, `pp_record`); each present only when not 0 |

These three count keys, each once, under the first cause the walk met
for it (`digest.causes.*` counts each of a key's causes); `digest.indeterminate` counts units, so the
`digest.indeterminate.<cause>` counters can add up to less than it.
`digest.cause.unaccounted.walk.depth` is the number of keys cut off by
the bounds of §12.1.

### 12.1 The walk's bounds and its stack

The walk recurses over types, keys and nested entities, and over
statements and expressions. Both recursions are bounded, and a stream
that would pass a bound is indeterminate with the cause
`unaccounted` `walk/depth` instead of going deeper:

| Bound | Counts | Value |
|---|---|---|
| `DEPTH_LIMIT` | nested streams other than statements and expressions (a type inside a type, a key's parent, a template argument list, a declaration stream) | 200 |
| `NODE_LIMIT` | levels of statement and expression recursion. A chain that the walk writes in a loop (operators, calls, member accesses, casts; `else if`, runs of labels, nested loop bodies) is one level whatever its length | 10 000 |

- The walk needs `slip_digest::STACK_SIZE` bytes of stack (64 MiB) and
  must run on a thread that has them. A caller checks before it calls
  (`spec/model.md` §8.5 "The stack"); the walk does not check for itself
  and does not grow a stack.
- `STACK_SIZE` is at least four times what both bounds can use, by
  measurement: a test walks to each bound over the deepest path of
  frames each area has (`frames_fit_the_stack` and the tests an area
  adds to it) and asserts the factor. The measurement that counts is the
  one of the **release profile** (`spec/harness.md` §9.3); the test
  profile's is a second check, with larger frames.
- An area that adds a recursion through `enter_node` or the depth count
  adds its path to that measurement in the same change. A recursion that
  enters neither count is a defect.
- The bounds and `STACK_SIZE` are part of the scheme (§11): a unit that
  is indeterminate for `walk/depth` under one value would have a digest
  under another.
- **Warmth-independent `DEPTH_LIMIT` (height rule and abort-memo invariance,
  WP-208):** whether a key, namespace view, probe key (`probe_u`, `listed`,
  `existing`), type digest, content digest, or constant content digest hits
  `DEPTH_LIMIT` must never depend on walk order or memo warmth. Every clean
  memoised entry stores its intrinsic `DEPTH_LIMIT` height
  `h = peak_depth - start_depth` (computed over the full computation window,
  including `view_cause` for keys) and is reused at entry depth `d` iff
  `d + h <= DEPTH_LIMIT`, updating `max_depth = max(max_depth, d + h)` so
  enclosing callers record the exact cold-walk height; otherwise the entry
  misses and falls through to a cold walk, with every side channel on. Pure
  `DEPTH_LIMIT`-aborted results (no cycle hit, no `NODE_LIMIT` hit,
  `self_rooted` unchanged, and per-unit when referencing a unit-local entity)
  are memoised per walk (swapped with `ProbeMemos` in probe mode and not
  discarded at key boundaries) keyed by `(entity/type/constant, view/mode,
  entry_depth)` — plus `(entity, view)` for namespaces that hit `walk/depth`
  at `depth == 0` (`depth_aborted_ns`, swapped with `ProbeMemos`) — bounding
  shared-DAG work past `DEPTH_LIMIT` with memory bounded by
  `entries × (DEPTH_LIMIT + 1) = entries × 201`. That bound is also the
  practical figure, not a worst case: a node of a DAG that passes the
  limit is reached at nearly every entry depth on the way down, so it
  holds about 200 abort entries, one per depth. Measured in the test
  profile (WP-208 fix round 2: `tests/depth_dag.rs`'s cases (a)–(d) and
  the re-walk, between n = 600 and n = 2000 nodes past the limit), each
  such node costs 1.5–4.9 ms and 30–39 KB of peak resident memory, about
  8–24 µs and 150–195 bytes per entry depth. Under `NODE_LIMIT`,
  memo-warmth dependence is the same defect class and remains open as a
  documented limit (`docs/wp/WP-208.md`).
- **When a pure abort is served (WP-208 fix round 3).** A pure abort met
  no cycle, so every in-progress check its computation made answered
  "absent": of the keys in progress, the content-keyed entities in
  progress, and the namespaces and entities whose `listed` and
  `existing` are in progress. Its entry is served only where each of
  those checks would answer "absent" again:
  - Each entry carries its *filter*: exactly the entities, by set, that
    its computation checked, with the filters of the pure aborts it was
    served (a computation that met no abort adds nothing to the
    computation around it).
  - The entry is served where none of them is in progress; elsewhere
    the lookup misses and the walk is cold. The entry's own entity is
    checked before the lookup, as the cold walk checks it.
  - Then every check the cold walk makes answers as the stored
    computation's did, and the cold walk is that computation: the hit
    equals the cold walk. A key the cut-off subtree entered may be an
    ancestor where the entry is asked for later; there the cold walk
    stops at it with `key/cycle`, and the entry is not served.
  - Clean memos need no filter. A computation that met no abort and
    reached an entity that is in progress where it is asked for later
    would reach that entity's computation, which reaches it: a cycle,
    which is an abort. A clean hit comes before the in-progress check
    and answers the same in any context.
  - A set put aside (the keys inside a content digest, both sets in
    probe writing) is replaced by an empty one. What a computation
    checks in it does not depend on the context and is not in the
    filter of a computation around. `listed` and `existing` entries,
    which probe writing does not swap, are also keyed by whether probe
    writing is on.
- **What a memo hit leaves out (WP-208 fix round 2).** A hit, clean or
  pure abort, stands for the computation it skips: its digest and cause,
  and everything else that computation writes. Each such side channel is
  of one of three kinds, and none needs a replay of its own:
  - *Replayed on the hit:* the per-stream records the caller reads at once
    (`left_out`, `op_refs` and the unit's local uses on a type hit, the
    names digest of a constant), stored with the entry.
  - *A join over the walk:* what the walk keeps across units (rule use;
    the lists' parents and keys, `record_parents`; the
    reached expressions; the matches of the table). Each is a set, or a
    map whose value per entity does not depend on the computation, or
    (rule use's traces) a map keyed by entity that keeps the value of the
    computation of least rank: 0 for a computation that met no abort,
    else 1 + the depth it was entered at, ties broken by the greater
    value. A join gives the same result in any order of the writes and
    absorbs a repeated one. Every computation that stores an entry wrote
    to these with the same channels on as the walk that hits it (no
    computation puts a channel aside but probe writing, whose memos are
    its own), so what a hit skips is already in them: the cold walk's
    result. Rule use is therefore that of the entity's key of least rank:
    a key that stops at the depth limit in one deep reference and is
    formed in a shallow one is counted, in every order.
  - *Written once, by a computation that does not depend on depth:* the
    operand unit, the emits and the templated mark of a content-keyed
    entity are kept only from a computation that met no abort or was
    entered at depth 0, the depth its unit is written at.

## 13. Completeness obligations

The claim "every field that code generation reads is digested" is kept
true by mechanism, not by review alone.

1. **Tables.** `digest-kinds.md` has one row for every variant of every
   Kiln enumeration the AST uses, and one row for every stored field of
   every AST record, payload, side record and cold map, each with a class
   (entity, type, value, child, name, flag, written, location, bookkeeping),
   a decision (`in`, `out`, `symbolic`, `demand`, `unsupported`). A field
   that packs several facts into one word has one row per fact and none
   of its own. A decoded form Kiln's interface returns in place of a
   stored record (a type view, a constant) and a type whose values are
   named constants have tables like any other.
2. **No wildcard.** Every dispatch of the walk over a Kiln enumeration lists
   every variant. A new variant in Kiln does not compile.
3. **Pinned schemas.** For every Kiln type the tables cover, `slip_digest`
   asserts at compile time that the type's `Snap::SCHEMA_HASH` is the value
   recorded when its rows were last reviewed. A Kiln change that adds,
   removes or retypes a field or variant does not compile, and names the
   type. The fix is to review the rows, then update the pin; the commit says
   what was reviewed.
4. **Tables against Kiln.** A test reads `digest-kinds.md` and Kiln's own
   schema descriptors (`kiln_snap::Schema`) and fails if a variant or field
   has no row, or a row names something that does not exist.
5. **Tables against tests.** Every row decided `in` names at least one
   *must-differ* test (§14); every row decided `out` with class *written*
   and every row decided `symbolic` names at least one *must-equal* test;
   every `demand` row names a *demand* test and every `unsupported` row
   whose construct Kiln can build an *indeterminate* test. A test fails
   for a row that names none or names a test that does not exist.
6. **What the pins cannot see.** A word whose meaning changes inside Kiln
   without its type changing (a per-kind operand, a bit of a flag word) is
   invisible to 3 and 4. Mutation tests (§14) and, when Kiln provides it, a
   public table of operand roles (`docs/design/05-kiln-interface.md` KR5)
   cover it; until then every such word is listed in "Open questions".
7. **Every instantiation has a unit.** The counter
   `digest.instantiated.unheld` (§2.2, §12) is 0 for both sides of every
   fixture the digest's tests parse (`tests/common`, beside
   `digest.emitted.unplaced`): what Kiln instantiated is read from Kiln,
   so a route by which an instantiation gets no unit fails the suite on
   the first fixture that takes it. A unit test
   (`demand::tests::unheld_reads_what_kiln_instantiated`) shows that the
   count reads Kiln's facts: with no unit written, it counts every
   instantiated body and default argument of the four shapes of WP-158.
   **Every body is in at least one unit** (WP-611): `digest.bodies.unheld` and
   `digest.bodies.twice` (§2.2, §12) are 0 for both sides of the same
   fixtures. The unit tests of `bodies.rs` hold two programs
   (`crates/slip_digest/tests/bodies/`) that have a body in each kind of
   place, and show that the count starts from the front end: with no unit
   written it counts every body. They pin `digest.bodies.twice` for each shape
   that §2.2 names, at C++17, C++20, C++23 and C++26, and 0 for its nearest neighbours.
8. **Operand sites** (WP-156). The operand sites are a class of their
   own (`digest-kinds.md` §11.11), listed by name: what a written type
   holds as an expression. Each holder of §2.4 and each site is a
   pair test of `crates/slip_digest/tests/differ/_/operands-*` (the name
   moves, the operand unit differs) and a mutation of the package's
   handback (the holder skipped, the test fails); a holder that a new
   Kiln type adds is a row of §11.11 before the walk reads it.
9. **Every written name is accounted for** (WP-156 fix round 3). The
   counter `digest.operands.names.unclaimed` (§2.4 "Conservation",
   §12) is 0 for both sides of every fixture the digest's tests parse
   (`tests/common`): an entry of Kiln's written-reference table that
   takes part is met by a stream, deferred to a part, or written at
   site 9, so a holder the walk does not read costs a duplicate-free
   entry, not a wrong answer. A unit test
   (`operands::ledger::tests::sweep_counts_what_no_unit_decided`) shows
   that the sweep counts what no unit decided. Layer S's census
   (`operands::census::SLOTS`) gives every stored written type of
   Kiln's role tables and schema descriptors a row, and its test holds
   the two together.
10. **Every dependent-lookup expression is reached or accounted for** (WP-122,
    `reach.rs`, `spec/landed/digest/WP-122.md`). An opt-in reach record
    (`ReachBits`, one bit per `Ast::exprs` node, `None` on the ordinary walk)
    marks every expression node the walk writes (first writing and
    back-reference) or reads via `own_spelling`, changing zero output bytes.
    `reach::audit` checks every unreached node of the audited `ExprKind`s
    (an exhaustive 98-variant ledger with no wildcard) against the accounted
    verdict classes (*read elsewhere*, *not part of the program*,
    *instantiation copy*), verifying exact AST `DeclId` ownership
    (`ExprOwnerMap`) so instantiation copies at the same raw `Loc` cannot hide
    live lookups; anything in no class lands in `unaccounted` and fails
    closed. The gate test `tests/reach.rs` checks the
    `(class, construct, count, example)` table against
    `tests/reach/expected.txt`, and each node's class against
    `tests/reach/nodes.txt`, over both sides of every pair directory.
    The unaccounted-node and refusal lists must match the pinned WP-433
    residual exactly. The fixture `equal/_/friend-head-constraint-requires-fn`
    has one unaccounted `BinaryOperator` at `main.cpp:9:47` on each side
    and six reach-net refusals. The broad libstdc++ TU has seven unaccounted
    `DependentScopeDeclRefExpr` nodes and nine reach-net refusals: three
    nodes at `streambuf:155:68` and four at column 61 of lines 84, 90, 95
    and 101 in `bits/streambuf_iterator.h`. Production map and verify
    leave `reach_net` off, and the ordinary digest streams leave these
    nodes unread. Kiln WP-5216 owns the copy-accounting record. Restore
    the zero assertions when the Kiln pin includes its correction.
    Behind `Options::reach_net` (off by default; implies `parse.written = true`
    in the worker so exact `decl_extents` are populated), `UnitLocator`
    locates strictly by exact `Ast::decl_extents` (never a fallback span,
    giving explicit instantiations their own written extents): any unit
    (templated or non-templated) whose exact extent holds an unaccounted
    unreached audited node becomes indeterminate with
    `Cause::Unaccounted("spelling/unreached")`, and any unaccounted node with
    no exact owner (`None`, including when the locator skipped a non-friend
    `Derived` owner) fails closed across every unit of the TU (and is counted
    by `digest.reach.unowned_unaccounted` and `digest.reach.tu_wide_triggers`
    when `reach_net` is enabled). A locator that cannot be built (an extent it
    cannot record, an inclusion chain it cannot follow) also fails closed
    across the TU, under its own cause `Cause::Unaccounted("reach/locator-broken")`,
    counted by `digest.reach.locator_broken`.

## 14. What the tests must show

- **Must-equal pairs** (`crates/slip_digest/tests/equal/`): two sources that
  differ only in something §1 rule 2 excludes; their digests must be equal.
- **Must-differ pairs** (`tests/differ/`): two sources that differ in one
  included fact; the digests must differ, and the differing unit must be the
  one the test names. One pair at least per `in` row.
- **Determinism**: every test source is parsed twice in one process and in
  two; all digests equal. On the corpora this is invariant (a) of the
  engineering plan.
- **Demand independence** (`tests/demand/`): a source, and the same source
  with an added declaration that only *uses* existing entities (forcing
  implicit members and instantiations); every unit present in both must
  be equal. One pair at least per `demand` row.
- **Indeterminate** (`tests/indeterminate/`): a source holding a construct
  decided `unsupported`; the unit that holds it must have the flag.
- **Inert rules** (§3.4, `tests/inert.rs`): every source of every pair
  test and of every rule case, walked under tables of rules that match
  nothing of it, gives the walk under the empty table, compared in full.
- **Mutation**: the catalogue of `spec/pitfalls.md`, each row a correct edit
  that must compare equal under its relocations and a wrong edit that must
  be caught.
- **Format**: the `digests` section round-trips, and every malformed
  encoding is rejected (`crates/slip_model/tests/`).
- **Completeness**: obligations 4 and 5 of §13.
- **Every cause** (WP-341, §10 "Every cause is kept"): every runner that
  digests a side of a test directory checks that the keys of the side
  with more than one cause are exactly the lines
  `crates/slip_digest/tests/every-cause.txt` holds for the directory and
  side. A line is `<dir>`, `<side>`, `<name>` and every cause of the key
  in its order joined by `; `, separated by tabs. A cause that a first
  cause hid therefore fails a test until a line names it, and so does a
  line that no longer holds. `subst_partial_match.rs` covers a waivable
  first cause (`substitution/row-miss`) with a row Slip could not read
  and each form of the account behind it.

### 14.1 What a pair test's `expect.txt` says

A pair test's directory (`spec/digest-kinds.md` §1.5) may hold
`expect.txt`. Its lines, each trimmed; a blank line and a line beginning
`#` are none (`# pending` marks a test the runner skips and lists):

| Line | Holds when |
|---|---|
| `changed <name>` | a key of the name has declared or `tu` units on both sides, and they differ |
| `added <name>` | side B has declared or `tu` units under a key of the name and side A has none |
| `removed <name>` | the other way round |
| `indeterminate <name>` | a unit of the name is flagged for a cause other than `Pending` (§10) |
| `indeterminate-a <name>`, `indeterminate-b <name>` | the same of side A or side B alone |
| `derived-added <name>` | side B has a derived unit (§2.2) under a key of the name and side A has none |
| `derived-removed <name>` | the other way round |
| `derived-changed <name>` | the derived units under a key of the name differ in any way, presence included; under `exact derived`, both sides have one and they differ |
| `exact derived` | a directive, not a line: the derived keys that differ between the sides are exactly the keys the `derived-*` lines name, each in the way its line says |
| `names-changed <name>` | both sides give a key of the name a names digest (§9 "The names digest"), and they differ |

1. Any other line is an error of the test, as is a line written twice
   and a second `exact derived`. The directive is exactly the text
   `exact derived`.
2. A name is the name of the key's first unit, from side A when A has
   the key. Lines are compared by name: a line names every key of its
   name, and two keys of one name that differ the same way are one line.
3. **`differ`** reads every line, and needs one besides the directive
   and the `indeterminate` lines. An `indeterminate` line there is
   `indeterminate <name>` or `indeterminate <name> (<cause>)`, the cause
   as §10 writes it: the units flagged for a cause other than `Pending`
   are, on each side, exactly those the lines name, and their keys are
   left out of what follows (WP-124: a pattern indeterminate while its
   instantiation shows the change). Over the other declared and `tu`
   units, the keys that
   differ are exactly the `changed`, `added` and `removed` lines, whatever
   the `derived-*` lines are. A `derived-added` or `derived-removed` line
   that does not hold fails the test, with or without the directive.
   Without the directive a derived difference no line names is free.
4. **`demand`** reads `added`, `derived-added` and `indeterminate-b`
   lines and the directive. The units of side B flagged for a cause other
   than `Pending` are exactly those the `indeterminate-b` lines name, and
   side A has none (WP-631: a use that instantiates a class can define a
   friend, §2.1a). Every unit both sides have is equal; the declared keys only
   B has are exactly the `added` lines and A has none B lacks; every
   `derived-added` line holds, and under the directive the derived
   differences are exactly those lines, so that an unnamed instantiation
   only B has, or any derived unit only A has, fails.
5. **`equal`** reads no line but `names-changed` (rule 6) and
   `indeterminate <name>` (the units flagged on both sides, as in rule 3,
   but compared like any other), and no directive: every unit both sides have
   is equal already, and a unit only one side has, declared or derived,
   fails the test (the derived groups are part of the `Digests`
   compared). **`indeterminate`** reads `indeterminate` lines only.
6. **Names** (WP-112). `differ`, `equal` and the rule suite
   (`tests/rules.rs`) read `names-changed` lines: the keys both sides
   give a names digest whose names digests differ are exactly those
   lines, so a names change no line names fails, and so does a line that
   does not hold. In `equal` a key with a names digest on one side only
   fails the test too, since its units are equal. A pair whose units are
   equal and whose strings changed is therefore an `equal` pair with
   `names-changed` lines.

## 15. The tree digest, the authentication tree and the spine

Structural verification (`docs/design/08-transform-api-v1.md` §9.2, WP-185)
compares an entity before and after an edit with **holes** at the edited
ranges so that every AST node outside the holes must hash equal. Because
verify parses only the post-image, map computes a self-authenticating
**spine** for each edited entity on demand.

The tree digest lives beside the flat entity digest of §1–§11: it changes no
existing entity stream, key, table row, or `scheme` (which stays 3), and
nothing is computed for an entity nobody asks about (`TreeContext`).

### 15.1 Tree digest `t(n)`

Every AST node `n` of an entity has a shallow digest `s(n) = H("slip.tree.shallow.v4", stream(n))`
(the domain names the tree encoding's version, `SPINE_WIRE_VERSION`, §15.6:
2 from WP-185 fix round 4, after FR3 moved the own-spelling facts into the
declarations' nodes and fix round 4 added `PARTIAL`; 3 from fix round 5,
which folds a declarator group's shared specifiers into its `DeclStmt`,
below; 4 from fix round 6, which marks scanned extents (§15.3), ends
statements without their `;` and binds the tree's identity into `a_root`;
a spine of another version is refused by name)
carrying only the semantic properties attributed to `n` (never source
locations, §1 rule 2), and an ordered list of child nodes `c_0, ..., c_{k-1}`
(AST walk order). Nodes are identified strictly **by position** (path of child
indices from the entity root), never by AST node identity: a node shared
between positions in an instantiated body DAG is hashed freshly at every
position it occupies, with no back-references.

- **Non-list node** (`flags.IS_LIST == 0`, not a transparent `ParenExpr`):
  - If `k == 0`: `t(n) = H("slip.tree.node.v1", s(n), H("slip.tree.empty.v1", ""))`.
  - If `k > 0`: let `M_t(c_0..c_k)` be the balanced binary Merkle root splitting
    `[lo..hi)` at `mid = lo + (hi - lo) / 2`, with leaf `t(c_i)` and internal
    node `H("slip.tree.merkle.v1", left, right)`. Then
    `t(n) = H("slip.tree.node.v1", s(n), M_t(c_0..c_k))`.
- **Transparent `ParenExpr`** (`flags.TRANSPARENT_PAREN == 1`, `k == 1`):
  `t(n) = t(c_0)`. Redundant parentheses therefore do not change `t(n)` while
  still carrying their own extent in `a(n)` so `locate` can target `(x)`.
- **List node** (`flags.IS_LIST == 1`, e.g. `CompoundStmt`, `ArgList`,
  `InitListExpr`, `ParamList`, `CtorInitList`, `Handlers`, `DeclStmt`
  declarator group, `Class` members, `Enum` enumerators):
  - Each child `t(c_i)` is mapped deterministically to a `2 × 2` matrix
    `M(t(c_i)) ∈ SL_2(F_p)` over the 12th Mersenne prime `p = 2^127 - 1`
    using the Bruhat/LU decomposition
    `[[1, u], [0, 1]] · [[1, 0], [v, 1]] · [[1, w], [0, 1]]`
    with `u, v, w` derived from `H("slip.tree.sl2.a.v1", d)` and
    `H("slip.tree.sl2.b.v1", d)` (`v != 0`, `det == 1 mod p` identically).
  - The balanced binary Merkle tree over `c_0..c_k` multiplies matrices
    `left · right (mod p)` (identity `I` for `k == 0`). Because matrix
    multiplication in `SL_2(F_p)` is associative and non-commutative, any
    contiguous unmodified segment of a list hashes identically regardless of
    list length or split boundaries while preserving element order.
  - `t(n) = H("slip.tree.list.v1", s(n), enc_64(M_0 · ... · M_{k-1}))`.

**A declarator group's shared specifiers (WP-185 fix round 5, WE-E1b).**
The declarators of a multi-declarator `DeclStmt` (`int a, b = g(1);`) are
children with their **own** extents (Kiln's `DeclExtent.own`), which leave
out the decl-specifiers they share. So the `DeclStmt`'s shallow digest
folds in the shallow digest of its first declarator: the first declaration
of the group whose `own` extent ends after the group's shared
decl-specifier prefix, which Kiln records (`DeclExtent::specs_end`, the end
of `DeclExtent::prefix()`; fix round 6). A tag the prefix defines (`struct
L { ... } const a, b;`, `enum E { x } a, b;`) is spelled inside the prefix
and is a child of its own, so it is skipped; round 5's rule (skip a
`CXXRecord` or `Enum` declaration) gave the same declarator on every group
test and corpus fixture, and is not kept: the tree reads Kiln's record and
does not re-derive it. Where no row of the group
records `specs_end`, or its ends are in another file, every declarator is
folded (fail-closed):
`s(DeclStmt) = H("slip.tree.shallow.v3", uv(12) · s_own · s(first))`,
where `s_own` is the statement's own shallow digest. That declarator's
stream holds every specifier the group shares: the written type and its
resolution, the storage class, `constexpr`, `inline`, `thread_local` and
the attributes. Holes on every declarator, or a run over all of them, thus
leave the specifiers in the `DeclStmt`'s node, which is a hole only for a
range equal to its whole extent, prefix included (Rule B). A change in the
first declarator's own facts changes `s(DeclStmt)` too: an edit of that
declarator alone differs (fail-closed, never a wrong equal). Groups at
namespace scope and fields are entities, each tree holding its own
specifiers; a `for`- and `if`-init group is a `DeclStmt` and is folded.

**Local objects by place.** Inside `t(n)`, a reference to a local object
(parameter, local variable, structured binding, local label) writes tag `6`
(`REF_LOCAL_PLACE`) together with the declaring name's place (`LocalPlace`:
either `Written { offset, len }` relative to the entity's first byte and
mapped through the caller's pre-image offset map on the post-image, or
`Implicit { ordinal }` for compiler-implicit locals with no written name).
Walk-order ordinals are never used for written locals, so adding or removing a
local inside an edit hole does not shift the digest of references outside the
hole.

### 15.2 Attribution table (entity digest field → node)

Every field of the flat entity digest (§1–§9, `spec/digest-kinds.md`)
attributes to an AST node; `own_spelling` facts produced while writing a
node's types or qualifiers are drained via `own_spelling::write_unit_list`
onto that node's own shallow stream. A fact lands in the node whose
expansion read it, and in no other (WP-185 fix round 3 part b): a
synthetic list node (`ParamList`, `CtorInitList`, `ArgList`, `Handlers`,
an init run) takes no fact, and every sub-build a node runs before its own
shallow digest is finished (a nested build of a child, a constructor
initialiser) runs with the node's pending facts held aside. So a
function's own type and exception specification are its declaration's
node's, not its `ParamList`'s, and a hole over a child never hides a
change to a fact of its parent.

| Entity digest area | Fields attributed to shallow stream `s(n)` | Owning node `n` & children |
|---|---|---|
| **Shallow domain prefix** | 1-byte domain tag (`1` Decl, `2` Stmt, `3` Expr, `4..11` synthetic list/root/init-run/placeholder) + kind code | Every node `n` |
| **Function / Method / Ctor / Dtor / Conv** (`decl_func.rs`) | `DeclFlags`, `FnStorage`, `FnSpec`, linkage, `ConstexprKind`, `Defaulted`, `inline`/`virtual`/`pure`/`final`/`override`/`deleted`/`explicit`, return type, `ExcSpec`, template head/args, attributes, cold decl data (`lexical_ctx` on every declaration node), `own_spelling` | Decl node; children: synthetic `ParamList` (list of `Param` decls, extent covering `(...)`), optional `CtorInitList` (list of `CtorInit` nodes, each covering `m(...)`), optional trailing `RequiresClause` `Expr`, optional body `Stmt`. The entity and definition trees of a constructor definition in a template are indeterminate (`tree/pattern-mem-initializers`): the flat walk reads Kiln's `pattern_mem_inits` record (WP-214, `digest-kinds.md` §9.5), and the tree has no node for it yet |
| **Variable / Field / Param / Binding / Enumerator** (`decl.rs`) | `DeclFlags`, storage/TLS/spec, `ConstexprKind`, `InitStyle`, declared `QualType`, bitfield width flag, alignment/attributes (including `attrs::own_attrs` and own `default_arg` on block-scope function declaration parameters), evaluated `ConstValue` (when read in entity mode), cold decl data, `own_spelling` | Decl node; children: optional bitfield/default/initialiser `Expr` |
| **Record / Class / Struct / Union / Enum** (`decl_class.rs`) | `DeclFlags`, `TagKind`, `DefinitionBits`, complete flag, base specs (virtual/access/base type), underlying enum type, scoped flag, attributes, cold decl data (`friends`, `record_pack`), `own_spelling`; named local classes/enums push onto `local.scopes` for `__func__`/`__PRETTY_FUNCTION__`/`__builtin_FUNCTION()` | Decl node (list); children: non-implicit member `Decl`s (and for lambda closures, capture init `Expr`s and call operator / call-operator template) / enumerators |
| **Typedef / TypeAlias / Namespace / Using / Friend / StaticAssert / Template / Concept / Guide** (`decl_scope.rs`, `decl_templ.rs`) | `DeclFlags`, underlying/aliased `QualType` or target `Ref` / `Nns`, `FriendKind`/`FriendTarget`, template parameter list & `default_giver` defaults from later redeclarations, attributes, cold decl data, `own_spelling` | Decl node; children: template parameters, requires clause `Expr`, pattern `Decl`, concept constraint `Expr`, static_assert condition & message `Expr` |
| **Resolved `definition` unit** (`demand.rs`) | Synthetic `DOMAIN_SYNTH_DEF_ROOT` + defining declaration's body/init attributes, `own_spelling` | Synthetic root for `definition_tree`; children: defining `ParamList`, optional `CtorInitList`, body `Stmt` (or var init `Expr`) |
| **Statements** (all 26 `StmtKind`s, `stmt.rs`) | `StmtKind`, statement-specific flags/headers (`IfKind`, `LoopKind`, `AsmData` strings/constraints/clobbers, `ContractKind`, `ExpansionForm`, label `LocalPlace`, `CaseData` range flag, `CoroutineBodyData` flags, `CXXTryStmt`), `own_spelling` | Stmt node (`CompoundStmt`, `DeclStmt` groups, `Handlers` have `IS_LIST`); children: sub-statements, conditions, init/inc (synthesised range-for `cond`/`inc` marked non-written), declarations, catch handlers |
| **Expressions** (all 97 `ExprKind`s, `expr.rs`) | `ExprKind`, `ExprFlags`, `ValueCategory`, `ObjectKind`, expression `QualType`, `ExprDeps`, operator/cast/trait/literal/char/string/radix/fp-override/predefined (with `local::write_scope_names`)/source-loc (with `local::write_scope_names`)/storage-duration/construction/new-init/non-odr-use tags, resolved `Ref` (callee / `DeclRefExpr` / member / constructor / destructor / operator / `NonTypeTemplateParm`), `Designator` / `OffsetofStep` metadata, `own_spelling` | Expr node (`InitListExpr` — with synthetic `DOMAIN_SYNTH_INIT_RUN` for GNU range runs `len > 1` — and synthetic `ArgList` have `IS_LIST`); children: sub-expressions, callee & `ArgList`, cast operand, init elements, lambda closure `Decl` (via `LambdaId`) |
| **Implicit conversions** (`ImplicitCastExpr`) | `CastKind`, target `QualType`, `ValueCategory`, `BasePath` steps, `own_spelling`; `L2R_SCALAR` flag set when `CastKind::LValueToRValue` on scalar type | `ImplicitCastExpr` node (implicit, `WRITTEN == 0`); child: operand `Expr` |
| **Types & Qualifiers** (`types.rs`) | Canonical/sugar type stream written into the owning node's shallow stream (`write_type`), with any `own_spelling` facts drained into the same node | Owning `Decl`, `Stmt`, or `Expr` node |
| **Local references** (`local.rs`, `refs.rs`) | `REF_LOCAL_PLACE` + `LocalPlace` (mapped written `(offset, len)` or implicit ordinal) | Referencing `DeclRefExpr`, `GotoStmt`, `AddrLabelExpr`, lambda capture, etc. |
| **Non-defining redeclarations' spellings** (`digest-kinds.md` §4.4 "Spellings" rule 13) | the `Redecl` entry `own_spelling::redecl_spellings` writes (each redeclaration whose own-spelling facts differ from the read declaration's), and the causes of its readings | The node of declaration `d` where the flat walk writes it (`decl_node(d, e)`): a template's node (the root of its tree; the pattern writes nothing), a member's or a variable's root, a block-scope declaration's own node (the eager children, `ParamList` and `CtorInitList`, take no fact of the node's: see above) |

**Context facts and how verify covers them.** Five cross-declaration context
facts are also checked by the flat entity digest and attributed onto the
owning root/parameter node in `t(n)` so `differ` corpus attribution holds
with zero misses:
- **Friends (`ColdDeclData::friends`, `FriendTarget`):** attributed to the
  befriending class definition via `decl_scope::class_definition`, while the
  befriended entity records the befriending class in its declaration node's
  `lexical_ctx`; verify also compares every unedited entity's full flat digest.
- **Lexical contexts (`ColdDeclData::lexical_ctx`):** written via
  `decl_scope::lexical` on **every declaration node** (the entity root and
  every declaration inside it: members, a template's pattern, parameters),
  as the flat stream writes it in every declaration's stream, catching added
  friend declarations, out-of-line member definitions moved to another
  namespace, and block-scope redeclarations. A friend redeclaration of a
  function template is in the redeclaration chain of the template's
  **pattern**, not of the template, so it is caught on the pattern node
  (WP-185 FR2: on the root only, it was missed). Verify also compares full
  flat digests for unedited entities.
- **Template parameter defaults from later redeclarations (`TemplateTables::defaults`):**
  resolved via `templ::default_giver` onto the template parameter node in `t(n)`
  and checked in the flat template unit digest.
- **Block-scope function declarations (`DeclStmt` holding `DeclKind::Function`):**
  attributed to the enclosing function via the block-scope declaration's `Ref`
  and its parameters' own `default_arg` and `attrs::own_attrs`, while the
  declared function entity records the enclosing function in its root
  `lexical_ctx`; verify checks both the caller's holed tree digest and the
  callee's full digest.
- **Redeclarations' spellings (rule 13):** a forward or in-class
  declaration of a templated entity whose found sets or
  instantiation-dependent spellings differ from the read declaration's is
  the `Redecl` entry of that declaration's node (table above), computed by
  the flat walk's own `own_spelling::redecl_spellings` with the same
  `(d, e)` and guards; a redeclaration that agrees writes nothing, so the
  node's digest is what it was without it (WP-185 fix round 3).

**`noexcept(expr)` and `explicit(expr)`.** As in the flat digest, a
computed exception specification is **value-based**: `noexcept(e)` writes
the evaluated specification (`ExcSpec`) into the declaration's shallow
stream and has no child, so `noexcept(sizeof(int) == 4)` and
`noexcept(sizeof(char) == 1)` hash equal. `explicit(e)` is
**expression-based**: the expression is a child of the declaration node
(`ColdDeclData::explicit_expr`), so two different expressions of the same
value hash differently.

The only digest outputs that remain outside `t(n)` are the separate `names`
digest of §9 (predefined/source-location string values compared across units
in verify's `names` check) and on-demand/derived units (which verify compares
as separate units or via `definition_tree`).

### 15.3 Authentication tree `a(n)`

Every node `n` carries:
- `flags: u8` (bit 0 `WRITTEN`, bit 1 `IS_LIST`, bit 2 `TRANSPARENT_PAREN`,
  bit 3 `L2R_SCALAR`, bit 4 `IS_EXPR`, bit 5 `SYNTHETIC_LIST`, bit 6
  `INDETERMINATE`, bit 7 `PARTIAL`; every bit is known from version 2).
  `PARTIAL` (WP-185 fix round 4): the node's extent spans source the tree
  does not hold below it — a declaration whose extent is its pattern's (an
  instantiated member whose body is not in this tree), a definition-class
  declaration (its definition is another tree), an instantiated field whose
  initialiser is not written, a class, class specialisation or partial
  specialisation that is not local (its members are their own entities) and
  every enumeration (its enumerators are not nodes). `locate` never returns a `PARTIAL` node for a
  range narrower than its extent (§15.5 rule b);
- `extent: opt<(offset: uv, len: uv, macro_expanded: bool, scanned: bool)>`
  relative to the entity's first byte (`base_offset` in `base_file`).
  `scanned` (fix round 6): an end of the extent was found by Slip scanning
  raw bytes, not from a Kiln record: a parameter list's parentheses
  (`scan_param_parens`, and the `ends_with(')')` test that chooses where
  it starts), a call's or construction's opening bracket
  (`find_next_punct`), a constructor initialiser's closing bracket when it
  extends the extent past its arguments (`scan_balanced_delim`), and a
  `goto`'s label and `;` (`scan_to_semicolon_after`); a synthetic list
  whose children include a scanned extent is scanned too. A scanned extent
  is never a hole's boundary (§15.5 rule (g)). No statement's or
  declaration's extent takes its `;` from the bytes any more: a
  declaration with a row in Kiln's table ends where `DeclExtent::full` ends
  (`DeclEnd::semi`), and a statement ends at its last recorded token, so a
  range over `g(1);` is a one-statement run of its list, not a hole on the
  `ExprStmt` (whose extent is its expression's). For a macro-expanded
  written node whose spelling lies in a macro body, `extent` is the written
  macro invocation or argument span and `macro_expanded = true`. Instantiated
  template nodes carry their pattern node's extent (Kiln KS9). The entity's
  first byte and every declaration's extent come from Kiln's `decl_extents`
  table (`FrontEndOptions::decl_extents` / `-fkiln-decl-extents`):
  `Ast::decl_extent(d).full` runs from a leading attribute or `template`
  through the decl-specifiers, so they are covered (e.g. `int e` in
  range-`for`, `int q = k` in `if`/`switch`). **A tree is defined only over
  an AST that has the table** (WP-185 FR2, SF-C): without it every
  `entity_tree` and `definition_tree` is indeterminate with cause
  `Unaccounted("tree/no-decl-extents")` (§15.6), so `t` and `a` never depend
  on the parse option. (Without the table the base falls back to the name
  and the extents before it are lost; Kiln records no table-independent
  declaration start for every declaration.) A declaration with no entry in
  the table, its own or its pattern's, has **no** extent in the tree (the
  name-based fallback is not a written extent), so it is never a hole
  (§15.5 rule a).
- `expr_info: opt<(ty: digest, value_category: u8)>` present iff
  `flags.IS_EXPR == 1` (`0 = LValue`, `1 = XValue`, `2 = PrValue`).

Each subtree also tracks `bounds: opt<(lo: uv, hi: uv)>` (the union of the
node's own extent and all descendants' extents) and `any_unknown: bool`
(whether any written node in the subtree lacks a file extent). Neither is on
the wire for a node: both are **derived** from the node's `extent`, `flags`
and its children's summary,
`bounds(n) = extent(n) ∪ children_bounds(n)` and
`any_unknown(n) = children_any_unknown(n) || (WRITTEN && extent == None)`,
where `children_bounds` and `children_any_unknown` are the union and the
disjunction over the children (`None` and `false` without children; the
child's own for a transparent paren).

The authentication digest `a(n)` is defined bottom-up and commits to every
subtree's `t`-summary (`MerkleT`: either a 32-byte `Hash` for non-list parents
or a 64-byte `SL_2(F_p)` matrix for list parents) in addition to its `a`
digest, `bounds`, `any_unknown`, and leaf `count`:
- `enc_merkle_t(Hash(h)) = (0u8, h)`; `enc_merkle_t(Sl2(M)) = (1u8, enc_64(M))`.
- Child leaf:
  `a_leaf(c) = H("slip.auth.leaf.v1", enc_merkle_t(t_leaf(c)), a(c), bounds(c), any_unknown(c))`.
- Internal binary Merkle node (splitting `[lo..hi)` at `mid = lo + (hi - lo) / 2`):
  `a_merkle(L, R) = H("slip.auth.merkle.v1", enc_merkle_t(L.t), enc_merkle_t(R.t), L.a, R.a, L.bounds, R.bounds, L.any_unknown, R.any_unknown, L.count, R.count)`.
- Empty children: `a_empty = H("slip.auth.empty.v1", "")`.
- Node:
  `a(n) = H("slip.auth.node.v1", s(n), flags, extent, expr_info, child_count, children_bounds, children_any_unknown, a_children)`,
  where `a_children` is `a_empty`, the children's Merkle root `a`, or for a
  transparent paren `a_leaf(c_0)`; `extent` encodes both of its bits.
- **The roots (fix round 6, SF-F1).** `t_root = t(root)`, the content's
  digest. `a_root = H("slip.auth.root.v1", u8 kind, opt<owner>,
  a(root))`, where `kind` is `0` for an entity tree and `1` for a
  definition tree and `owner` is the entity's key (absent when the entity
  has none, and then the tree is indeterminate, `key/none`). A spine
  carries the kind and owner, and `check` recomputes `a_root` from them, so
  a spine that passes `check` against a stored `a_root` is of the unit it
  says. The image (the translation unit, `image_id`) is in neither root: a
  spine stays content-addressed across translation units (§15.6).

Because `SL_2(F_p)` multiplication in `t(n)` is associative, checking `t_root`
and `a_root` without binding each pruned block's `t`-summary in `a_leaf` /
`a_merkle` would allow rewriting two or more pruned blocks while preserving
their matrix product. Committing `enc_merkle_t` inside `a_leaf` and `a_merkle`
binds every pruned block's exact `t`-summary under collision-resistant BLAKE3
all the way to `a_root`.

**Where every field is committed.** A pruned block under a `Branch` has its
`t`, `a`, `bounds`, `any_unknown` and `count` committed by the parent
`a_merkle`. A pruned block that is a node's **whole** children (no `Branch`
above it) has no `a_merkle` above it: its `a` is `a_children`, its `count`
is `child_count`, its `t` enters `t(n)`, and its `bounds` and `any_unknown`
are `children_bounds` and `children_any_unknown`, committed in `a(n)` (WP-185
FR2, MF1; before that nothing bound them, and a spine could set them to
`None` / `false` and stop `locate_in_spine` above a child it hides). The
root's own `bounds` and `any_unknown` are derived (above) from fields `a_root`
commits. `check` (pruned and `FullTree`), the `FullTree` cache check and the
decoder's `FullTree` rebuild compute `a(n)` with the same inputs. So a spine
cannot change any pruned block's `t`, `a`, `bounds`, `any_unknown` or
`count`, nor any expanded node's `shallow`, `flags`, `extent`, `expr_info` or
`child_count`, without breaking `a_root` or `t_root`; the Merkle shape is
fixed by the counts (`check` refuses a split other than `mid = lo + (hi - lo) / 2`).
`spine.places` is not committed (§15.6); the types table only spells each
`expr_info.ty`, which `a(n)` commits.

### 15.4 Holed digest `holed(entity, holes)`

A **hole** is either `Hole::Node { path }` (a single node) or
`Hole::ListRun { path, start, end }` (a contiguous half-open run
`[start..end)` in a list node, where `start == end` represents a zero-length
insertion gap).

- **Non-expression node hole**: replaced by `H("slip.tree.hole.v1", "")`.
- **Expression node hole**: replaced by
  `H("slip.tree.hole.expr.v1", expr_info.ty, expr_info.value_category)`.
  **Absorbed scalar `LValueToRValue` (`08` §9.2 rule 5):** if a parent node `p`
  has `flags.L2R_SCALAR == 1` and its single child `c_0` is a `Hole::Node`
  (or is a chain of `TRANSPARENT_PAREN` nodes whose single inner node is a
  `Hole::Node`), `p` itself is replaced by the expression hole marker carrying
  `p.expr_info` (the post-conversion type and `PrValue`), so an lvalue hole
  and an rvalue hole in an rvalue context hash identically.
- **List run hole `[start..end)`** (for any `start <= end`, including
  `end - start == 0, 1, 2, ...`): the entire run is replaced by the single
  matrix `M_hole = Sl2::from_digest(H("slip.tree.hole.v1", ""))`, so the
  parent's `SL_2(F_p)` product is `M(prefix) · M_hole · M(suffix)`. Because
  `M_hole` does not depend on `end - start`, inserting, deleting, or replacing
  any number of list elements hashes identically.
- **Overlapping or touching runs** in one list are **merged** first: a
  `Hole::Node` on a list child that is not an expression counts as the run
  `[i..i+1)`; the runs are sorted, and each run that starts at or before the
  end of the one before it joins it (`[1..3)` and `[2..5)`, or `[1..3)` and
  `[3..5)`, give the digest of `[1..5)`; a gap `[3..3)` after `[1..3)` is
  absorbed). Each merged run is one `M_hole`. Any other hole at an index
  inside a merged run is absorbed by it.

### 15.5 Finding a hole: `locate(tree or spine, range)`

Given a relative `ByteRange { offset, len }`:

1. **Coverage.** An interval `[lo, hi)` covers `range`:
   - If `range.len > 0`: `lo <= range.offset && range.end() <= hi`.
   - If `range.len == 0` (insertion point): `lo < range.offset && range.offset < hi`
     (strictly inside; a zero-length range at a child's first byte `lo` or last
     byte `hi` is **not** covered by that child — it falls in the gap between
     siblings).
   - **Narrow/missing own extent (WA6):** a child covers `range` whenever
     either its own `extent` OR its subtree `bounds` covers `range`. Descent
     therefore enters any child whose `bounds` covers `range` even when its
     own `extent` is missing or narrower than its spelling (such as rewritten
     `<`/`<=>` comparisons, Kiln K1/K8, or `template for` expansion
     statements). When descent stops at a non-list node `n`, `locate` returns
     `TreeError::Unaligned` if `n`'s own `extent` is missing or does not cover
     `range`, or under rules (a)–(f) below: `locate` never widens a hole to a
     node that would swallow unedited code.
   - **Fail closed (WP-185 fix round 4, WA-d2, WA-d3).** A hole must not be
     larger than the edit where the tree cannot show that the rest of the
     hole is unedited. Where descent stops at a node `n` (after Rule B, so a
     range equal to `n`'s extent is unaffected):
     - **(a)** a node whose extent would be a fallback (no `decl_extents`
       entry for the declaration or its pattern) has no extent, so it is
       never a hole; nor has a declaration statement whose first
       declaration has none (an instantiated local, which Kiln does not
       link to its pattern: the statement's scanned extent would be its
       first token);
     - **(b)** a range that falls in a part the tree does not hold — `n` is
       `PARTIAL` (§15.3) and `range` is strictly narrower than `n`'s extent,
       or empty — is `Unaligned` (an edit to the body of `A<3>::g`, whose
       tree has no body);
     - **(c)** the root is a hole only when `range` equals the root's
       extent;
     - **(d)** at every stop node that is not a list, with children or
       without, a range strictly narrower than the node's extent (or empty)
       is `Unaligned`: written types, names, keywords, specifiers,
       attributes and operators have no node of their own, so a hole over
       the enclosing node would hide its other children and its other own
       facts (a childless `int x;` against `int x [[maybe_unused]];`, the
       edit on `int`). A hole is therefore a node's exact extent or a list
       run, and (b) and (c) add nothing while (d) stands. This rule
       subsumes the earlier one (a narrower sub-range overlapping a child).
       It is to be **removed when D17 / Kiln KR13 make written types
       nodes**; until then edits that touch only part of a node (a written
       type, a name, a keyword, an operator) are refused (the cost is
       measured in WP-185's fix round 4 section).
     - **(e)** (fix round 5, WE-E1) a list run's ends are holed whole, so
       for a non-empty `range` every child of the run — the first and the
       last among them — lies wholly inside `range`: its own extent and its
       bounds (when it has them) inside `range`, and the first and last
       child **have** an own extent (an instantiated declaration statement
       with bounds only is never a run end). Otherwise `Unaligned`:
       `g2(1); return` over `int a = g2(1); return a + g(5);` would hole
       the whole `return` statement, hiding `g(5)`. Rule (d) is this rule
       for one node; (e) is it for the ends of a run.
     - **(f)** (fix round 5, N-E1) a non-empty `range` that finds no child
       (`start == end`: whitespace or a comment between two children) is
       `Unaligned`; an empty `range` there is an insertion point (Rule D).
     - **(g)** (fix round 6) a scanned extent (§15.3) is never a hole's
       boundary: a node whose extent is scanned is never a hole (at Rule B
       and at the end of descent), a run's first or last child whose own
       extent is scanned makes the run `Unaligned`, and a gap (an empty
       run) in a list whose extent is scanned is `Unaligned` (whether the
       place lies inside the list's delimiters is read from that extent).
       A non-empty run in such a list stays: its ends are its end
       children's own extents, which Kiln records. So no hole depends on
       Slip's reading of the bytes, which a macro supplying a bracket or a
       `#if` inside the list could mislead. The cost: an insertion at the
       end of a parameter or argument list, and a range over a whole
       constructor initialiser `m(v + 1)`, are refused until Kiln records
       the punctuation's places (WP-185 fix round 6, the request to Kiln).
2. **Global tie rules.**
   - **Rule A (implicit nodes):** an implicit node (`flags.WRITTEN == 0`) is
     never returned as a hole. Descent passes transparently through implicit
     nodes; if no written descendant covers `range`, return `TreeError::Unaligned`.
   - **Rule B (equal-extent written nodes):** if the current node is written
     (and not `SYNTHETIC_LIST`) and has `extent == Some(e)` with
     `e.range() == range` (when `range.len > 0`), stop immediately and return
     this **outermost** written node (whether macro-expanded or not, e.g.
     functional cast over construction or `DeclStmt` over `VarDecl`).
   - **Rule C (multiple matching nodes / duplicate macro argument):** if at
     any descent step strictly more than one child's subtree covers `range`
     (or a range spells two sibling/separate positions such as a macro
     argument expanded twice), return `TreeError::Unaligned`.
   - **Rule D (list run):** when descent stops at a list node (`IS_LIST`)
     because no single child covers `range`, the hole is `Hole::ListRun { path, start, end }`:
     - If `range.len == 0`: `start == end` is the gap index where every
       preceding child with a known extent ends `<= range.offset` and every
       following child begins `>= range.offset`.
     - If `range.len > 0`: `[start..end)` is the contiguous run of children
       whose extents overlap `range` (plus any children bracketed between them);
       each of them must lie wholly inside `range` (rule (e)), and a run with
       `start == end` (a range in whitespace between statements) is
       `Unaligned` (rule (f), fix round 5; before it, a zero-element run).
3. **Spine soundness (`TreeError::SpineTooShallow`).** When `locate_in_spine`
   inspects a `SpineMerkle::Pruned { bounds, any_unknown, .. }` at a level
   where `range` could be covered by a child inside that pruned subtree
   (`any_unknown` is true, or `bounds` covers `range`, or in a list `bounds`
   overlaps `range`, or on a non-list parent a multi-leaf pruned subtree's
   `bounds` overlaps a non-empty sub-range), `locate_in_spine` refuses with
   `TreeError::SpineTooShallow` rather than stopping at the parent.
   **List-run ends (WP-185 FR2).** Rule D reads each child's **own**
   extent (or, without one, its bounds); a pruned block has only its
   subtree's bounds, and a many-leaf block's first and last bounded leaves
   may lie anywhere inside it. So in a spine a run's first and last children
   must be expanded (`Leaf`), and an insertion index must come from a
   `Leaf` or a count-1 pruned block (whose bounds are that child's);
   otherwise `locate_in_spine` refuses with `SpineTooShallow`. `spine()`
   expands exactly those children. Rule (e) reads the run's interior
   children through the Merkle: a `Pruned` block wholly between the ends is
   checked by its bounds (inside `range`, else `Unaligned`), a `Leaf` by its
   own extent and bounds, as in the tree. Rules (f) and (g) are applied on
   the Merkle path as in the tree (`sf_f4_…`, `rule_g_…`).

### 15.6 The spine, canonical wire format, and tree fallback

`spine(tree, places)` builds a minimal self-authenticating `Spine` covering
every `place` in `places` (the edit sites and every copy source inside a site):

- **The TU's refusals (WP-185 fix round 4, WA-d1, N-d1):** before any
  other cause, every `entity_tree` and `definition_tree` of a TU takes, in
  order: `K9_TU` when the walk holds an address space, `K6_TU` when it
  holds a Kiln K6 / K-e1 site
  (WP-191 fix round 5) (the predicates by which the flat walk refuses the
  whole TU, shared, not copied), then `Cause::Error` in an error TU (a
  declaration Kiln found invalid without a substitution-failure mark, or an
  erroneous expression reachable from a Kiln AST root, with
  `ExprDeps::ERROR` or kind `RecoveryExpr`). The tree context checks
  Kiln’s one-based `Ast::reachable_exprs()` bitmap once for the unit.
  Its roots include all declarations, even those allocated during a
  failed trial. Arena-only expressions can be left behind by SFINAE,
  constraint and type-trait probes (Kiln `spec/ast.md` §5.1). Kiln's
  recovery may change what other declarations mean, and two entities that
  share a key (`struct S { int x; int x; }`) have one flat unit but a tree
  each. Every key whose flat unit is indeterminate has an indeterminate
  tree (`determinacy_flat_indeterminate_tree_indeterminate`). The key's own
  cause is the tree's too (fix round 5, SF-E1): the walk merges the cause
  of an entity's key (`local/lambda-in-key`, `undeclared_local`, ...) into
  every unit keyed by it — the entity's, its `definition` unit, `Derived`
  ones of a local entity included — so `entity_tree` and `definition_tree`
  take it after the TU's refusals and the builder's own, and the corpus
  test covers `Derived` and `definition` units
  (`indeterminate/_/lambda-in-lambda-requires-clause` pins it).
- **The verdict is the tree and the flat walk together (fix round 5,
  WE-E2; `08` §9.2 rule 3).** A tree hashes a written type by its
  canonical form, so what a name in an unevaluated operand of a written
  type resolves to (`decltype(make(1))`, `W<sizeof(make(1))>`) is in no
  node; it is in the flat walk's operand unit, a `Derived` unit keyed under
  the entity (§2.4), and so are the entity's other resolved and
  `default_argument` units. Equal holed digests are therefore not a
  verdict. **An edited entity's flat `Derived` units must be equal and
  determinate**, and its own flat unit determinate: `tree::edit_verdict`
  takes each side's image (a tree, or a stored spine with its roots), its
  places, and a `FlatSide` that only `FlatUnits` makes from a walk of the
  same image, and returns `Refused` (a flat cause on either side: the
  unit's, or a `Derived` unit's under it at any depth; or a tree error),
  `HoledDiffers`, `DerivedDiffers` (the `Derived` units under the unit,
  at any depth, differ as multisets of `(key, digest)`: an
  instantiation's `default_argument` unit's operand unit is two levels
  down), or `Aligned`. For an entity tree
  the side leaves out the entity's `definition` unit and the units under
  it, which the definition tree's side (`FlatUnits::definition`) holds;
  where no site lies in the definition, that unit is compared flat like
  any unedited unit. Every other `Derived` unit is compared whole: an edit
  inside a default argument, a `noexcept` operand or a constant's
  initialiser that changes that unit's stream is not aligned
  (fail-closed). `holed`, `holed_at_places` and `holed_from_spine` are the
  tree's half only.
- **The verdict's inputs are paired (fix round 6, SF-F1).** A tree and a
  `FlatSide` each record their identity: the owner (the entity's key), the
  kind (entity or definition tree) and the image (`image_id`: `H("slip.tree.image.v1",
  count · per file (subject path, opt<BLAKE3 of the file's original
  bytes>))`, computed by `TreeContext::new` and `FlatUnits::walk` from the
  same `Input`). Before anything else `edit_verdict` returns
  `Refused(Mispaired(m))`, where `m` is:
  `Keys` when the two sides' flat sides are of different units; `Kind`
  when a side's flat side or tree is not of the kind its place requires
  (an entity's side: entity; a definition side: definition); `Owner` when
  a flat side's owner is not its tree's; `Image` when a flat side is of
  another image than its tree (the post-image's flat side on the pre side,
  or the reverse); `SameImage` when the pre and post sides are of the
  same image (WP-185 closing commit, SF-G1: an edit changes bytes of its
  own translation unit, so an honest pre and post image always differ);
  `Definition` when a definition side is given on one side only, holds a
  definition side of its own, or its flat side is not its entity's
  `FlatSide::definition`. The checks run in that order (`Keys`, then
  each side's `Kind`, `Owner` and `Image`, then `SameImage`, then
  `Definition`).
- **The definition (N-F5).** With definition sides (a site in the
  definition tree), the definition is decided as the entity is, holed and
  derived. Without them its unit is compared **flat**: present on both
  sides or neither, equal own digests and equal derived units, else
  `DerivedDiffers`. So an entity's verdict never leaves its definition
  out.
- **The spine path.** A stored spine stands for the pre-image's tree. The
  pre side's `FlatSide` must come from a flat walk of the pre-image
  (verify re-parses the pre-image for each observer it checks); map
  stores no `FlatSide`. The spine holds its owner and kind (bound by
  `a_root`, §15.3) but no image, since it is content-addressed across
  translation units: the caller states the pre-image's `image_id` with
  `t_root` and `a_root` (`Image::Spine`), and nothing binds that
  statement. So a caller that holds only a spine and the post-image
  **can** call the verdict, with the post-image's `FlatSide` and the
  post-image's `image_id` stated on the spine (WP-185 re-check g,
  SF-G1). That call is refused by `SameImage`: both sides are of the
  post-image. A flat side of another image than the one stated is
  refused by `Image`. What the image check cannot see is a pre side
  taken from another translation unit's walk: that pairing is the
  caller's to get right, and the first caller brings a design revisit of
  how callers pair the verdict's inputs (WP-185, "Closing commit and
  park").
- **Indeterminate trees refused:** if `tree.cause.is_some()`, `locate_in_tree`,
  `holed`, `holed_at_places`, `spine`, and `copy_source_from_tree` all return
  `Err(TreeError::Indeterminate(cause))`. The root node also carries
  `NodeFlags::INDETERMINATE` (committed into `a_root`), so `check`,
  `holed_from_spine`, `copy_source_from_spine` and `locate_in_spine` (WP-185
  FR2, SF-D) refuse even a manually constructed spine for an indeterminate
  tree. A tree over an AST without Kiln's `decl_extents` table is
  indeterminate (`Unaccounted("tree/no-decl-extents")`, §15.3).
- Along each path to a place, every ancestor node is expanded; at each level
  the balanced binary Merkle tree expands any subtree whose authenticated
  `bounds` covers an active or stopping place, has `any_unknown == true`, or
  brackets a terminal list run, replacing all other subtrees with
  `SpineMerkle::Pruned`; in a list, the first and last children of a
  place's run and the child at its insertion index are expanded to `Leaf`s
  (§15.5). A block of `N` statements therefore needs at most
  `ceil(log2 N)` sibling pairs per site (at most 14 for `N = 10 000`).
  Building is linear in the expanded nodes' children: each level's Merkle
  summaries are computed once (`O(k)` for `k` children), not once per
  split.
- **Exact tree fallback:** `spine` stores `SpineBody::FullTree(tree.root)` if
  and only if its canonical encoded byte length is `<=` the canonical encoded
  byte length of `SpineBody::Pruned` (skipping `FullTree` serialisation only
  when `pruned_len < total_tree_nodes * 35`, since every `TreeNode` encodes at
  least 35 bytes). Every operation (`check`, `locate_in_spine`,
  `holed_from_spine`, `copy_source_from_spine`, `encode`, `decode`) accepts
  both variants transparently.
- **Never a spine its own decoder refuses (WP-185 FR2, SF-A):** a body is a
  candidate only if it is within the decode limits below (depth and items,
  counted as `decode` counts them). If the pruned body is not, `spine`
  stores the full tree; if neither is, `spine` returns
  `TreeError::SpineLimit("entity tree deeper than MAX_DECODE_DEPTH")` or
  `SpineLimit("entity tree has more nodes than MAX_DECODE_ITEMS")` (and
  `SpineLimit("more places than MAX_DECODE_ITEMS")` for the places). A pruned
  chain is deeper than its tree (a node, its Merkle branches and a `Leaf` per
  level), so a deep honest entity falls back to the full tree before its
  tree reaches the limit.
- **Content key and `places` authentication:**
  `spine_key(t_root, a_root, places) = H("slip.spine.key.v1", t_root, a_root, sorted_dedup(places))`.
  Two observers that produce the same entity roots and the same set of places
  (including a template specialisation instantiated identically in two
  observers) therefore produce the exact same spine content key.
  `spine.places` is **not** authenticated by `(t_root, a_root)` (because
  `(t_root, a_root)` is an entity property shared across place sets); it is
  bound by `spine_key` when fetched by key, and `check`, `locate_in_spine`,
  `holed_from_spine`, and `copy_source_from_spine` never read `spine.places`
  (they take `site_places` exclusively from the caller's plan), so modifying
  `spine.places` cannot alter any hole location or holed digest.
- **Verification (`check(spine, stored_t_root, stored_a_root)`):** iteratively
  recomputes both `t_root` and `a_root` with no holes (checking all flag bits,
  `SL_2(F_p)` validity, `child_count` agreement, `MerkleT` variant agreement,
  absent `INDETERMINATE` flags, and for `SpineBody::FullTree` that every
  in-memory node's cached `(t_digest, a_digest, bounds, any_unknown)` matches
  its recomputed values) and rejects on any mismatch.
- **Copy sources:** `copy_source_from_spine(spine, t_root, a_root, place)`
  verifies the spine first, locates `place`, and returns its authenticated
  `node_digest` (`t(n)` for a single node, or `H("slip.tree.run.v1", enc_64(M_run))`
  for a list run), `extent`, and `expr_info`.

**Canonical binary wire format (`SPINE_WIRE_VERSION = 4`):**

The version is the tree encoding's: the wire format and the shallow
streams (§15.1). `Spine::decode` refuses another version with
`TreeError::Version(found)`, before reading anything else, so a spine from
an older or newer build is refused by name, not merely unequal. Version 1
predates FR3's own-spelling move and fix round 4's `PARTIAL` (bit 7 unused);
version 2 predates fix round 5's declarator-group fold (§15.1), so a
version-2 spine's `DeclStmt` shallow digests are not this build's;
version 3 predates fix round 6's identity, scanned extents and statements
without `;`.

```text
Spine       := version: u8 (= 4)
               owner:   opt<digest>                       // the tree's entity key
               tree:    u8                                // 0 = entity, 1 = definition
               places:  list<(offset: uv, len: uv)>       // strictly ascending
               types:   list<digest>                      // strictly ascending (deduplicated)
               kind:    u8                                // 0 = Pruned, 1 = FullTree
               body:    SpineNode (kind = 0) | TreeNode (kind = 1)

NodeHead    := shallow:   digest
               flags:     u8                              // bits 0–7 (bit 7 PARTIAL)
               extent:    opt<(offset: uv, len: uv, bits: u8)>  // 1 = macro, 2 = scanned
               expr_info: if flags.IS_EXPR { (ty_idx: uv, valcat: u8) }
               children:  uv                              // child_count

SpineNode   := NodeHead, if child_count > 0 { SpineMerkle }

SpineMerkle := tag: u8
               0 (Pruned) => count: uv (> 0),
                             t: if parent.IS_LIST { Sl2(64B) } else { digest },
                             a: digest,
                             bounds: opt<(lo: uv, hi: uv)>,  // lo <= hi
                             any_unknown: bool
               1 (Branch) => left: SpineMerkle, right: SpineMerkle
               2 (Leaf)   => SpineNode

TreeNode    := NodeHead, child_count × TreeNode (pre-order)
```

`Spine::decode` is iterative (explicit heap stack), enforces strict ascending
order on `places` and `types`, checks `lo <= hi`, `count > 0`, `SL_2` canonical
range and `det == 1 (mod p)`, known flags, known extent bits and tree kind, type index bounds, and zero
trailing bytes (the last two pinned by
`fr5_sf_e3_decode_refuses_trailing_bytes_and_a_zero_pruned_count`), and bounds every count, length and depth before it reserves
anything for it (WP-185 FR2, MF2):

| Bound | Rule |
|---|---|
| depth | an item at decode depth `> MAX_DECODE_DEPTH = 65 536` is refused. Pruned body: a node at `d`, its Merkle at `d + 1`, each `Branch` half one deeper, a `Leaf`'s node one deeper than the `Leaf`. `FullTree`: the root at `0`, a child one deeper than its parent |
| items | at most `MAX_DECODE_ITEMS = 2 000 000` nodes and Merkle entries are read |
| places count | `<= MAX_DECODE_ITEMS` and `<=` bytes left `/ 2` (a place is at least 2 B) |
| types count | `<= MAX_DECODE_ITEMS` and `<=` bytes left `/ 32` |
| `FullTree` child count `k` | with `pending` children announced and not yet read: `pending + k <=` bytes left `/ 35` (a `TreeNode` is at least 35 B: shallow 32, flags 1, extent tag 1, child count 1; `expr_info` only with `IS_EXPR`), and `read + pending + k <= MAX_DECODE_ITEMS`, both checked at the head before anything is pushed; the children of a head are one counter, not `k` tasks |
| Pruned-body child count, `Pruned` count | reserve nothing; `check` requires each node's `child_count` to equal its Merkle's leaf count, and each `Branch` to split its count at `mid` |
| `uv` values | an offset, length, bound, count or type index above `u32::MAX` is refused |

So a 41 B input claiming two million children is refused at its first head.

Every function over a tree or a spine is iterative or recursive only along
a balanced split (at most `log2` of the children, under 32 frames): `Drop`,
`Clone`, `PartialEq` and `Debug` of `TreeNode`, `SpineNode` and
`SpineMerkle` (hand-written; `Debug` prints a node's own fields and its
number of children), the hole trie's `Drop`, `decode`, `encode`, `check`,
`locate_in_tree`, `locate_in_spine`, `holed`, `holed_from_spine`,
`copy_source_from_spine` and `spine` (which clones nothing per level). Untrusted
input therefore cannot overflow the call stack, and an honest tree of
`MAX_DECODE_DEPTH` levels is processed on an 8 MiB thread (WP-185 FR2, MF3).

## Tests

- `crates/slip_digest/tests/tree_spine.rs`, `crates/slip_digest/tests/tree_spine_corpus.rs`,
  and `crates/slip_digest/src/tree/{sl2,merkle}.rs` —
  §15, the tree digest, authentication tree, holed digest, `locate`, spine
  verification, canonical wire format, tree fallback, adversarial forgery and
  depth tests, and full-corpus attribution/`locate` regression probes (WP-185).

- `crates/slip_digest/tests/equal.rs`, `differ.rs` — §14 pairs, one
  directory of sources per test under `tests/equal/` and `tests/differ/`.
- `crates/slip_digest/tests/determinism.rs`, `demand.rs`,
  `indeterminate.rs` — §14.
- `crates/slip_digest/tests/tables.rs` — §13 obligations 4 and 5.
- `crates/slip_digest/tests/runner.rs` — §14.1, the runners' reading of
  `expect.txt`, over the fixtures of `tests/runner/`.
- `crates/slip_digest/tests/records.rs`, `trace.rs` — §4.4.
- `crates/slip_digest/tests/reach.rs`, `tests/reach/expected.txt` — §13
  item 10, the reach audit gate and reach net (WP-122).
- `crates/slip_digest/tests/names.rs` and the `names-changed` lines of
  the pairs — §9 "The names digest" (WP-112).
- `frames_fit_the_stack` in `crates/slip_digest/src/expr.rs` and the
  tests each area adds to it — §12.1.
- `crates/slip_model/tests/formats.rs` — §11, the section's encoding;
  `crates/slip_model/tests/sections.rs` — the `names` section
  (`model.md` §8.7).
- `spec/pitfalls.md` and its tests — the mutation catalogue.

## Open questions

- Kiln has no "complete the translation unit" step, and advises against
  forcing one (resolving a `noexcept` can instantiate; defining an implicit
  member can diagnose). §2.3 therefore keeps demand-driven state apart
  instead. Kiln's own advice goes further (digest only what is written and
  leave instantiations out); this spec keeps instantiations as derived
  units because dependent lookups resolve only there
  ([03](../docs/design/03-equivalence.md) §7 row 6). If derived units prove
  unstable between equal programs, the fallback is to compare them only in
  a stricter mode.
- Whether two parses of the same input give the same instantiation order
  matters only to performance here (the digest sorts), but is assumed by
  the determinism test's failure messages.
- Recognising a literal that came from `__LINE__` and its relatives (§9)
  needs a public location query in Kiln (KF3). Until then such literals are
  written by value, and a transform that moves lines sees a difference in
  units that use them.
- `sizeof` and `alignof` are covered by their operands (§6). A direct layout
  digest per class (size, alignment, field offsets, vtable slots) would be
  an independent check of the same facts and is cheap if Kiln exposes its
  layout query.
- Detail by list of files, and storing unit lists for owned files by
  default so that a mismatch needs no second parse.
- A type-alias template specialisation is transparent like any alias. Is
  there a case where the alias chosen changes a deduction or a mangled name
  that code generation reads?
- §1 rule 8: if digests of different observers are ever compared (to
  verify a shared header once for many observers; the agreement check of
  `verify.md` §8), the options and the target have to enter the digest
  first, as one more unit of the `tu` group.
- A cold map with no entry for a node writes the empty form of its rows
  (`digest-kinds.md` §2.1), several bytes hashed for every declaration
  and expression, so that the stream does not depend on which maps Kiln
  filled. If `digest.bytes` shows this to matter, the rows can be limited
  to the kinds that can have an entry; that changes `scheme`.
- The order unit lists no instantiated variable (§2.1). Kiln emits them
  at a fixed place, and a program that relies on unordered
  initialisation can observe it.
- An entity's attributes are an ordered list over its declarations, so
  moving a pure flag (`cold`, `noinline`) from one declaration to
  another, or repeating it, is reported as a difference. Removing that
  needs a table saying, per attribute kind, whether it is a flag,
  whether the first one decides or whether each one counts. In the same
  way `[[gnu::x]]` and `__attribute__((x))` differ (`AttrNode` `syntax`),
  though Kiln reads the spelling only to check `noreturn` and
  `nodiscard`.
- Attributes that only affect diagnostics (`[[nodiscard]]`,
  `[[deprecated]]`) are included. A policy to exclude them would let a
  transform change them without declaring it.
