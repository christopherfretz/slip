# Verify: side effects of instantiations that no chosen outcome records

2026-12-22. Design answer for the hole of probes/631 (`call_init`: exit 7
before, 50 after, verify accepts with 0 findings in every mode).

Sources. Slip `origin/main` ed4c90c1a (`spec/`, `crates/`), Kiln at Slip's
pin ec5500e90 (`kiln_ast`, `kiln_sema`), the twin table
`probes/631/TABLE.txt` (5668e21283), and what the Kiln side answered
tonight. Nothing was built. Every C++ claim marked **[run]** was compiled
and run here with clang++-19 and g++-14 (C++20, `-O0` and `-O2`); the rest
is reasoning.

## 0. Recommendation in short

Claim T (`verified-by-outcome-design.md` §2.1) assumed an instantiation
matters only through the units that refer to it. Two things break that: an
instantiation can **write state that later code reads without asking for
the instantiation** (a friend definition given to a function declared
elsewhere; a variable definition whose initializer runs at start-up), and
some **readers leave no compared record** (constant or dynamic
initialization; folds a compiler makes by itself).

Compare two small facts, recorded at the source:

- **F1, a reader's verdict**: per static or thread variable, constant or
  dynamic **decided at the declaration**, the value, the destruction word
  (Kiln's static-init fact after WP-5584).
- **F2, the writers' places**: per unit, the ordered list of
  **side-effecting instantiations**, each with the written declaration
  during which it happened. Only two kinds of instantiation are in it (§2).

Every other instantiation is a memo whose content is already compared.

## 1. Taxonomy

"Today" means `spec/verify.md` §4 steps 1 to 5 (`crates/slip_verify/src/
compare.rs`, `outcome.rs`) over the units of `spec/digest.md` §2.2 to §2.4.

**What a not-chosen thing can trigger.** A rejected candidate's conversion
attempt, a deduction, a failed or discarded substitution, a `requires`
check, an unevaluated operand or argument-dependent lookup can complete a
class specialization; instantiate a constexpr or deduced-return function
body, a constant-usable variable's definition, a default argument, a
default member initializer or an exception specification; define a
defaulted member or comparison; fill the satisfaction cache; create
closure types.

**Channels, and whether today's comparison sees them.**

1. *Content fixed at the first point* (a class's members and the partial
   specialization it was made from, a function body's bindings, a default
   argument, a default member initializer, an exception specification, a
   defaulted comparison's body, a variable template's value). An earlier
   point sees fewer declarations and fewer complete types. Example **[run]**:
   `acme::hit(const Probe<Fwd>&)` rejected, `Probe<Fwd>` reads
   `IsComplete<Fwd>` while `Fwd` is incomplete; later `IsComplete<Fwd>::value`
   is 0 for 1 (7 to 50, both compilers). *Caught*: each is a derived unit
   both images have, compared by content (`verify.md` §4 step 3, line 2106;
   `digest.md` §2.2 line 228, "Every instantiation has a unit"). Expected
   `derived_changed`; not run.
2. *Specialization declared after the instantiation.* Explicit: an error in
   the post-image on both compilers **[run]**; caught if Kiln issues it
   (`kiln_sema/src/templ/spec.rs:1592`). Partial: clang silently uses the
   primary (7 to 50 **[run]**), GCC rejects; caught as channel 1 (`from`
   differs).
3. *Friend definition injected into a function declared elsewhere*
   (stateful metaprogramming; the hole). The reader names the function
   through its other declaration and never asks for the class. **Open.**
   The friend's definition is a `resolved` unit `definition`
   (`digest.md` line 223), and one side only, or the same on both sides at
   another place, is no finding. Variants **[run]**: the definition is lost
   when a candidate is lost (post fails to link); a namespace-scope
   redeclaration written after the instantiation makes a hidden friend
   reachable (7 to 50).
   A *hidden* friend (declared only in its class specialization) is not in
   this channel: it is found only by lookup through that class, and that
   lookup completes the class itself, also through a template argument
   **[run]**; an unrelated parameter type does not find it **[run]**.
4. *Constant or dynamic initialization of a static or thread variable.*
   The verdict depends on which constexpr functions are defined at the
   declaration. **Open**: Kiln writes `eval` for `constexpr` and `const`
   integral variables only (`digest-kinds.md` §11.3, line 7547), and Slip
   keeps the static-init facts off (`digest-kinds.md` line 2768,
   `slip_kiln/src/check.rs:89`).
5. *Order of start-up initializers of instantiated variables.* Unordered by
   the standard; both compilers run them in instantiation order. Example
   **[run]**: a rejected template candidate with `char (*)[R<T>::r]` defines
   `R<E>::r` early; two counters swap (7 to 50, both). One side only is
   caught by the emitted rule (`compare.rs:835`); **both sides in another
   order is open** (`digest.md` line 308: "order not digested").
6. *Folds a compiler makes by itself*: `__builtin_constant_p` and the
   early-static fold. Their moment differs per compiler and `-O` level
   **[run]**: clang 7 to 50, g++ `-O0` 7 to 7, g++ `-O2` 7 to 50. **Open**;
   never evaluated in a Slip parse.
7. *Completeness of a type at a point.* A non-template class: a matter of
   position, unchanged by a rename. A specialization: the reader completes
   it (a recorded outcome, or channel 1). A reader that tests completeness
   without completing: none known in clang; **not audited in Kiln**.
8. *Stored constant-evaluation results* (template arguments, array bounds,
   `noexcept`, traits, `requires`, a capture that depends on a `const`
   variable being constant): caught (`digest.md` §6, line 2325; §7).
   `std::is_constant_evaluated` in a static initializer is channel 4 with
   another value **[run]** (7 to 50, both compilers, C++20 and 23).
9. *Satisfaction cache, implicit members, deduction guides, deduction*:
   read only through stored results and chosen callees; caught.
10. *What is emitted.* One-sided emitted units: caught (step 3). A function
    used on both sides whose only definition was injected: channel 3.
11. *Closure numbering, local discriminators.* Lexical per context; the
    mangling number is a fact of the closure (`digest-kinds.md` line
    6444), so a shift is a difference, not a silent change.
12. *Diagnostics in one image only*: the post shard is not `ok`; where only
    clang rejects, the limit "One front end" (`verify.md` line 5457).

So the class is: **writers** 3 and 5 (state others read without
re-triggering it) and **readers** 4 and 6 (no record). 1, 2 and 7 to 12
are outcomes already.

**Which twins are well-defined changes** (`TABLE.txt`). Of the 16
non-template programs, 14 use `__builtin_constant_p` (12 change on clang
only, the two `_bcp_t` on both) and 2 (`plain_*_conv_init`) are the
early/late shape; of the 5 without an unsatisfied check, 3 are early/late
and 2 the builtin. So **none of the 21 shows a run-time change the standard
defines**: the builtin is not standard C++, and `early`'s value is
unspecified ([basic.start.static]/3; a Kiln-built BEFORE returns 50).
Under each early/late twin lies a well-defined flip all the same: "`late`
has a constant initializer" (`constinit` is rejected before, accepted
after). Well-defined run-time twins of the same shape exist outside the
table: `is_constant_evaluated` (channel 8), non-template completeness
(channel 1), the lost definition (channel 3, a link error). The template
rows `_inj_over`, `_inj_req`, `_complete*`, `_poi_adl` are well-defined
and change a compared outcome.

**What Slip should promise.** (P1) Every fact the language defines is the
same, "constant initializer or not" and the value included. (P2) Where the
standard leaves a choice the compiler makes from the unit (which rejected
candidates instantiate, [temp.inst]/9; the point of instantiation,
[temp.point]/7; the order of unordered initializers; builtin folds), the
**state** those choices read is the same at the same places, so a compiler
that instantiates as the model does chooses as before. (P3) A result that
was unspecified before stays unspecified. A finding says `defined` (F1
differs) or `placement` (only F2 differs); both refuse by default, because
an old codebase depends on its initialization order whatever the standard
calls it.

## 2. The facts

- **(a) every implicit instantiation with its first requirer**: sound, and
  refuses legitimate migrations wholesale (a new candidate in `acme`
  instantiates a trait or a parameter class early all the time). Not a
  gate; it is the source F2 is filtered from.
- **(b) "became defined at", as an order against the unit's
  declarations**: the right shape, needed only for instantiations that
  write readable state. That is F2.
- **(c) constant or dynamic, and the value**: exact, no noise, an outcome
  code generation reads (`digest.md` §1 rule 1). That is F1. Alone it
  misses channels 5 and 6, and 14 of the 16 twins.
- **(d) values of constant-evaluated expressions**: already compared.
- **Observed state at the observer**: exact, but the wrong backbone. The
  completion entry points have 136 call sites (Kiln's census) and almost
  every answer is "complete, after instantiating": rows that cannot
  differ. The readers that escaped are not asked in a Slip parse at all
  and are asked at compiler-specific moments, so there is no one answer to
  record. Where the front end does ask, the verdict costs the same and is
  an outcome (F1). Keep it for the residue: a question Kiln answers
  **without** instantiating (channel 7, reflection queries) becomes an
  operand of the asking unit.

**F2 precisely.** A side-effecting instantiation is one of:

- **E1**: an implicit instantiation (a class specialization or a member
  class of one) that declares a friend function or friend function template
  **with a definition**, where the entity has at least one declaration
  whose lexical context is not that specialization. Slip already separates
  these (`digest.md` §2.2, "instantiated outside its class", line 223).
- **E2**: an instantiated variable definition whose F1 word is dynamic or
  whose destruction is registered.

Each entry is `(kind, entity key, class key for E1, anchor)`, in order.
The **anchor** is the key of the written namespace-scope declaration being
parsed when it happened (a function body is its function), with its
ordinal among declarations of the same key, or `end-of-unit` for the
pending drain. Keys are Slip's mapped keys, not locations, so line lengths
and spellings do not matter, and a header's declarations key the same in
every unit; the list is per observer.

**Why this is complete for the taxonomy.** If F2 is equal, the same
readable side effects exist at every written declaration in both images.
All other instantiation state is reached only by a reader that triggers it
(content compared, channel 1) or through stored results. So every reader,
recorded or not, at any compiler's moment, reads the same. F1 adds the one
unrecorded reader whose moment the language fixes, and with it covers
writers this list missed. "Something depends on it" is decided by
classifying the **writer** from AST facts, never by finding readers.

**Left open, named**: a reader inside the same declaration as a moved
event (for a static local, F1 covers it); channel 7's audit; reflection.

## 3. What Kiln records today

- Point of instantiation: `kiln_ast/src/templates.rs:175`, `:197`; invalid
  for a completion a conversion attempt requires. No cause, no order.
- Class completions in order: `completed_records`
  (`kiln_ast/src/decl.rs:2227`, `:3584`), with an epoch per **top-level**
  declaration (`top_level_ends`, `:2231`, `:3600`). A namespace block is
  one top-level declaration: too coarse for LLVM-style code.
- Function definitions instantiated, in order, with the top-level index:
  `fn_def_insts` (`decl.rs:2235`, `:3621`).
- Variable definitions instantiated: at a reference, with the namespace
  member holding the reference (`ref_var_insts`, `templates.rs:539`); at
  the end of the unit, in order (`end_of_tu_defs`, `:524`). **E2 is
  readable today.**
- Pending queue: `kiln_sema/src/templ/pending.rs:14`, drained at `:179`.
- Static-init facts: `kiln_sema/src/static_init_facts.rs:33`, decided at
  the end of the unit (defect, WP-5584); `kiln_ast/src/ast.rs:2067`.
- Rejected non-template candidates and their conversions: nothing.

**Asks, three, all general.** K1: WP-5584 (the verdict at the declaration,
as clang's `CheckCompleteVariableDeclaration` and Kiln's own `constinit`
check). K2: one **instantiation log**: class completions and function
definitions get the anchor `ref_var_insts` already gives variables (the
namespace member being parsed, or the drain), in one ordered list. It
needs no place, so it is truthful where the point is invalid. K3, an
audit, no record: every place the front end tests "complete / defined /
instantiated" without instantiating, and every evaluation code generation
makes by itself; each becomes on-demand or an operand row. Filling the
invalid places is diagnostics quality only.

## 4. How verify uses it

- **F1**: the fact's words are written in the variable's resolved `value`
  unit. A difference is an ordinary `derived_changed` or `changed`.
- **F2**: one unit of the `tu` group, `<effects>`, holds the list. Any
  difference is finding **`side_effect_moved`** (added, lost, reordered or
  re-anchored entry), naming the entity and both anchors. No exemption
  applies to it and no tier waives it (R1 of step 5 fails on any finding
  that is not `derived_indeterminate`). It lives in `compare`, so ordinary
  mode, the ladders and the judged engine give one verdict.
- **Stage 1 form**, before K2: an E1 entry in either image is finding
  **`side_effect_unplaced`** (its place cannot be shown unchanged).
- **Waivers.** `substitution/row-unresolved` and `substitution/no-account`
  (`slip_digest/src/subst.rs:116`, `:128`) may join W1 (`outcome.rs:29`)
  for an observer that has neither finding. Why that is safe: a name such
  a row withholds can only matter by changing an outcome (compared), by
  instantiating something (content compared when both have it, emitted
  rule when one has it), or by adding or moving a side effect (F2). What
  is waived already (W1, the spec-row miss, WP-345's acceptance of a
  one-sided attempt when the selection is unchanged) is exposed to the
  same hole today; `call_init` needs no waiver at all.
- **Cost.** E1 is a test on each instantiated class's friends, which the
  walk visits already. The list has 0 entries in most units; a unit with
  thousands of instantiations writes none of them. F1 is one word per
  static variable, evaluated once by Kiln.

## 5. Expected noise

Naive rule (a) on LLVM would refuse whenever `acme` gains a candidate whose
check completes `ArrayRef<T>`, `Optional<T>`, `function_ref<...>`, an
iterator facade, or a trait behind `enable_if` (`operator<<` on
`raw_ostream`, `hash_value`, `format_provider`, `DenseMapInfo`). All of
those are pure memos: no entry in F2. ADT's friends defined in class
templates are hidden friends: not E1. Template statics such as analysis
keys are constant-initialized: not E2. Expected entries on lib/Support:
E1 none, E2 a handful that do not move.

**The one measurement**: a census in the walk on the lib/Support slice
(C++17 and C++20, both images; the common libstdc++ 14 headers come with
it): observers with at least one E1 entity, the entities named; beside
it, from counters that exist
(`verify.derived.only_pre`, `only_post`), observers whose instantiation
sets differ at all, which is what rule (a) would refuse.

## 6. Tests

Refused (wrong twins): all 55 of probes/631 with both waivers on, each by a
named rule: `call_init`, `sat_init`, `ctor_init`, `plain_*_conv_init`;
template candidate (`template_adl_inj_req`); completeness
(`template_adl_complete` and the non-template form of §1 channel 1);
specialization after instantiation (explicit: post not `ok`; partial:
`derived_changed`); `__builtin_constant_p` (`plain_adl_conv_ref`,
`call_plain_bcp`, `plain_adl_conv_bcp_t`); `requires` (`sat_bcp`); a
default argument (rejected `auto hit(T t) -> decltype(dflt(t), t.nope(),
0)` with `dflt(T, int = sizeof(Inj<T>))`, **[run]** 7 to 50); and four new
ones, all **[run]** on both compilers:

```cpp
// is_constant_evaluated (defined change): in call_init replace early/late by
constexpr int pick() { return __builtin_is_constant_evaluated() ? flag(Tag{}) + 49 : 7; }
int late = pick();  int main() { return late; }
// order of unordered initializers
inline int next() { static int n; return ++n; }
template <class T> struct R { static const int r; };
template <class T> const int R<T>::r = next();
namespace acme { template <class T> int hit(T, char (*)[R<T>::r] = 0); }
int x = hit(legacy::E{});   // global hit(A) chosen
int main() { int a = R<int>::r, b = R<legacy::E>::r; return a == 1 && b == 2 ? 7 : 50; }
// lost definition: dep has legacy::hit(const Inj<int>&); E moves; no sizeof(Inj<int>)
int late = flag(Tag{});     // post: undefined reference
// late redeclaration: Tag declares no friend; after x: constexpr int flag(Tag);
```

Accepted (right programs): a parameter class with no friends completed
early (`sizeof` later); a hidden friend `flag(Inj*)` used later; a trait
instantiated on one side only by a rejected `enable_if` candidate; a
constexpr variable template instantiated early with the same value; two
dynamic template statics in unchanged order; with K2, an E1 whose anchor is
unchanged while other instantiations move.

## 7. Staging and stop rule

1. **Now, Slip only**: the census of §5.
2. **Stage 1, Slip only**: `<effects>` with E2 from the existing Kiln
   tables (word "dynamic" read from the emitted mark until K1), and
   `side_effect_unplaced` for E1. This closes the 16, the 5, and the 30
   `no-account` runs, and **both waivers proceed**. On a rename, F1 is not
   needed for this: a verdict cannot flip without an E1 or a compared
   difference (definitions otherwise appear by position or on demand).
3. **Stage 1b**: K1 lands, pin moves, static-init facts on, F1 compared.
   Needed for transforms that reorder declarations, and as the second line.
4. **Stage 2**: K2; `side_effect_unplaced` becomes `side_effect_moved`.
   Build only if the census finds E1 in real code.
5. **Stage 3**: K3's findings; reflection; the invalid places.

**Stop rule.** The direction is wrong if a wrong twin is found that has
equal F1, equal F2 and equal compared units: the list of writers is then
not closed. Fall back to the strict gate (the full anchored instantiation
log equal, from K2) for the two waivers, and measure its refusals. It is
too blunt, not wrong, if the census finds E1 in more than about 1 in 100
observers: go straight to stage 2.

## 8. Least sure

1. That E1 and E2 are the only readable side effects: argued from how clang
   instantiates and about 20 small programs. Kiln's non-instantiating
   completeness tests were not audited (K3).
2. That today's comparison refuses the non-template completeness and
   partial-specialization twins: from the specs, not run.
3. That the walk can tell E1 exactly for friend templates and member
   classes: `digest.md` §2.2 read, the code not.
4. When clang folds `__builtin_constant_p` in an eagerly emitted function.
   My probe met another clang rule **[run]**: a friend referenced before
   its definition is injected stays undefined to the end of the unit (g++
   defines it on demand). F2 does not depend on either.
5. C++26 reflection: a consteval block in a class template may be a
   writer, `is_complete_type` a reader that does not instantiate.
6. Another compiler's instantiation set ([temp.inst]/9): equal anchors in
   Kiln's model are no proof for g++ (`verify.md` line 5460's limit).
7. That `ref_var_insts` plus `end_of_tu_defs` is g++'s initializer order
   too (one program agreed).
8. The 30 `no-account` runs were not read; taken as friend injection
   through `hit(const Inj<int>&)`, as reported.
