# WP-631, E2 side: start-up order of instantiated variables. Redesign

2026-12-22. Design decision; supersedes the E2 half of
`verify-instantiation-side-effects-design.md` (§2 "anchor", §7 stage 2) and
the anchor model of Kiln WP-5589 (rule R10). E1 (friend definitions) is not
touched.

Sources. The probes branch at 9c1eb0adea97 (`probes/631/{order,anchor,late,
moments,collision}`, `moments/DIFFERENCES.md`, the `queue_*` programs), Slip
`origin/main` `spec/digest.md` and `spec/verify.md`, the three messages of the
front end's team and the implementer of today. Nothing was built. One
program was compiled and run here (g++-14, clang++-19, C++17 and C++23), marked
**[run]**; everything else is from the measured tables or is reasoning.

## 0. Decision

1. **Stop modelling a compiler, and stop comparing the front end's own
   order.** No anchor chosen among several needs, no LATE_BODY, BODY_UNSURE,
   inherited anchor, no kind table in Slip. The front end's start-up order is
   measured to be neither g++'s nor clang's; any rule that reads it is luck.
2. **Compare the input of every schedule instead of one schedule's output.**
   The record is a **request log**: every request the front end makes of any
   implicit instantiation (variable definition, function definition, class
   completion; later the smaller memoized steps), first *and later, cached or
   not*, with who raised it. Slip compares it **per requirer**, never as one
   stream in the front end's order. The only orders that survive are the order
   of the text at depth 0 and the order of the text inside one instantiated
   body. Neither is a scheduling choice of any front end.
3. **Rule.** In a unit that has an instantiated variable with a start-up
   action and at least two start-up actions in all, the mapped request logs of
   the two images are equal, or it is a finding that refuses.
4. **The candidate as written is right in kind and too small in content.** A
   log of *variable* needs with `via` is not enough (measured:
   `queue_root_only`), and neither is variables plus bodies: a **class
   completion moved by a plain, non-template overload** changes g++'s order
   with every variable and body need equal (**[run]**, §2.3). No existing
   record sees that program, so the coarse rule cannot be made sound on
   existing records. The log is the rule; the coarse rule is the interim.
5. **Not the "stated limit plus warning" alternative** (§7). It stays
   available to the user as a named, listed acceptance, never the default.
6. Measurements come first (§6); they decide recording mode and narrowing,
   not the choice of rule.

## 1. Why three rounds failed

Each round asked "where does compiler C place variable V" and answered with
one more scheduling fact about C (which bodies are late, in what rounds, what
counts as a need). That list has no end: it is C's implementation. The front
end's team measured the consequence: compiled with its own toolchain,
`nondep_*` behave like neither compiler, `rounds_plain` like g++,
`mix_const_plain` and `unsure_after_late` like clang. So:

- an equal **definition order** or **anchor** in the front end proves nothing
  about either compiler (`queue_*`: equal lists, g++ 9 to 6);
- a difference in them refuses right programs for reasons no compiler has.

What all compilers share is the *text*: which construct asks for which
instantiation, in which order inside one body, in which evaluation context.
What they differ in is *when they act on a request*. A record of the requests
is the same for all of them; a record of the acting is one of them.

## 2. The claim (question 1, and the front end's point 6)

### 2.1 Statement

Let G be the **request graph** of a unit:

- **nodes**: depth 0 (the written unit), and every implicitly instantiated
  thing that can itself raise requests (a function body, a variable's
  initializer, a class being completed, a default argument, a default member
  initializer, an exception specification, a constant evaluation, a
  substitution of a signature);
- **per node, an ordered list of requests**: target, evaluation context,
  whether raised inside a check whose result may be thrown away; at depth 0
  also the gap between ordinary start-up variables it stands in;
- the ordinary start-up variables themselves, in order (the `<order>` unit,
  already digested and compared).

**Claim.** If G is equal in the two images (after Slip's key mapping) and the
compared outcomes are equal, then the start-up order of the unit is unchanged
under every compiler that satisfies:

- **S1 (function of the text).** Its instantiation schedule, and from it its
  start-up order, is a deterministic function of G and of properties of the
  entities (constexpr, deduced return type, const integral, virtual, ...;
  those are the same entity in both images and compared as units).
- **S2 (same requests).** The requests it makes are the ones the front end
  makes. It may act on them at other moments, or ignore some kinds.
- **S3 (labels fine enough).** Two requests it treats differently differ in a
  recorded field.
- **S4 (no spelling).** Its order does not depend on the spelling of names,
  on addresses, or on other units.

Every measured behaviour is an instance of S1: g++'s late bodies and queue
rounds, its at-once kinds, "order by first need", clang's hand-over order,
"used default arguments only", "takes a need in an uninstantiated template".
None of them is in the rule.

### 2.2 Position on point 6

"Equal logs = equal under the front end's observation order; evidence, not a
proof" is **true of a flat log compared as one stream, and not the claim made
here.** Compared per requirer, the observation order is used only where it is
the order of the text. For that reading the log must have three properties,
and the front end's proposed row `{var, at, frame, via}` has none of them yet:

1. **Closed under `via`.** Whatever can appear as `via` or `frame` must also
   appear as a *target*: a row for each request of that body, variable
   initializer or class. Otherwise "what raised the raiser" is missing
   (`queue_root_only`; §2.3).
2. **Cached requests are rows.** A request whose answer already existed must
   still be logged. This is what makes a requirer's list independent of the
   front end's schedule: without it, the list of body B holds "class C" only
   if B happened to be the first to ask in the front end's order.
3. **The context of the request itself** (potentially evaluated, constant
   evaluated, unevaluated; inside a discardable check), beside the frame of
   the innermost instantiation. `mix_sa_plain` and every dropped candidate
   differ in it, and repeats cannot be dropped soundly without it (§3.3).

With these, an equal log is a **sufficient condition under S1 to S4**, and the
only soft assumption is S2: a request one compiler makes and the front end
never makes is in no log. That is a statement about the front end's
*visibility*, not about its *order*; point 2's measurement (its order is
nobody's) does not weaken it. It is not a proof of g++'s order and the spec
must not say so; it says "no request moved, as far as the front end issues
requests".

### 2.3 A program the candidate log accepts **[run]**

```cpp
// d.h
inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; C(){} };
template<class T> constexpr int cf(){ return sizeof(C<T>); }
struct A{ template<class T> A(T){} }; inline int hit(A){return 0;}
namespace legacy{ } namespace acme{ int hit(C<int>); }
// m.cpp (pre; post: legacy -> acme)
#include "d.h"
namespace legacy{ struct E{int v;}; }
inline int y(){ return cf<int>(); }
int x=hit(legacy::E{});
int a=next(); int c=next();
int main(){ return a*16+c*4+X<int>::m; }
```

g++-14: **27 to 45**; clang++-19: 45 to 45; C++17 and C++23. Call it
`class_moved`. The dropped candidate is an ordinary function, found by
argument-dependent lookup after the move: the everyday effect of this
migration, with no SFINAE. Its conversion check asks for `C<int>` complete.
g++ had deferred `cf<int>`'s body, so this is its first completion, which
makes `af<int>`'s body at once and with it `X<int>::m`, now before `a`. A
front end that makes `cf<int>` at once (clang, and ours as reported) completed
`C<int>` at `y` in both images: equal variable needs, equal body needs, equal
definition order, no failed attempt, no one-sided unit. Only a row "class
`C<int>` requested at depth 0, in the gap before `a`, inside a candidate
check" differs, and only if cached requests are rows. (Expected for our front
end from its reported behaviour; to be run there.)

### 2.4 Every wrong class, and the field that differs

| class (programs) | what differs in G |
|---|---|
| round 0: `order/{swap,swap_dep,cross,cross_dep,sa_cross,grain}` | a depth-0 row is added: `X<..>::m`, constant context, inside a check; its gap is told by `at` + `member` (`grain`) |
| written moves: `anchor/da_*`, `dc_*`, `oocdef`, `nested_sa` | a depth-0 row changes gap or place in the depth-0 list |
| `anchor/sw_{N,S,C}_wrong`, `dc_*` | the same, and the rows are told apart by frame "default argument" / "default member initializer" (item e) |
| `anchor/cc_*` (8) | the depth-0 row of the **constant** variable `vt`/`wt`/`ct`/`zt` moves; targets are all instantiated variables, not only dynamic ones (item b) |
| round 1: `late/ifu_fn_root` | two depth-0 rows exchanged; the default-argument row stays |
| round 2: `late/same_gap_*` (13) | a depth-0 row is added inside a check (`vt<int>`, `X<int>::m` or `cf<int>`) |
| `late/root_{fn,mem,varfn}__move` | the depth-0 row of `X<int>::m` changes gap (item c) |
| `late/root_{fn,mem,varfn}__cand` | a depth-0 row is added in the gap between `a` and `c` |
| `late/extern_*_mv_def`, `anchor/expl_move_*` | the row of the explicit instantiation directive changes gap (item f) |
| round 3 hole 1: `unsure_after_late` | the depth-0 row of the lambda's call operator changes gap |
| hole 2: `mix_{const,sa,vt}_plain` | two depth-0 rows exchanged inside one gap |
| hole 3: `rounds_*`, `queue_{constexpr,variable}_added`, `queue_root_only` | a depth-0 row is added whose target is a **function body** (`h<int>`, `gI<int>`, `pfI<int>`): item a, as a row and not as a "queue moment" |
| `queue_{constexpr,variable}_moved` | the first depth-0 row of `gI<int>` moves over that of `gL<int>` in one gap |
| hole 4: `nondep_same_gap` | a row with frame "template body at parse" moves in the depth-0 list (item d) |
| `nondep_gcc_moves` | two depth-0 rows exchanged; the template-body row stays |
| new: `class_moved` | a depth-0 row is added whose target is a **class completion**, already cached |

No list inside an instantiated body differs in any of them; the differences
are all at depth 0. The per-body lists are needed for the claim (S1 reads
them) and for narrowing (§6.3), not to separate today's programs.

### 2.5 What the log cannot see, and what we do there

| blind spot | treatment |
|---|---|
| a request one compiler makes and the front end never does (how far a failing candidate is substituted, [temp.inst]/9, a fold the compiler tries by itself) | **stated limit.** Found instances are front-end defects (it issues the request, the row follows): fixed at the source, never patched in Slip. Attack shapes A5, A6 measure it |
| another unit: which unit's copy of the initializer runs | already a finding when a unit begins or stops emitting the variable (emitted one-sided rule). Link order is not ours |
| layout that depends on a symbol's name (section sorting, ordering files, LTO) | **stated limit**: names change in every migration |
| modules, header units | rows raised while the imported unit was built belong to that unit's log and are compared there. In the importer an imported entity has no rows of its own: any difference in a row that targets one, or in the import order (`<order>` holds it), is a finding |
| `extern template`, explicit instantiation | the directives are rows; the target keeps the EXTERN_DECL fact. No model of g++'s place: any difference is a finding (refuses the right `extern_out_cls_d_*`, `expl_extern`) |
| what only g++ defers | not modelled; covered by S1 as long as the request is a row |
| `thread_local` instantiated variables, function-local statics | initialized at first use: run-time order, equal code. Not gated. A7 checks it |
| `-O`, LTO merging initializers | out of scope |

## 3. The record asked of the front end (question 2; its questions 4a to 4c)

### 3.1 Rows

One row per observed request, in observation order:

`{ target, at, member, frame, via, ctx, side, defined }`

- **`target`**: what is requested. **Tier 1 (required, each has a measured
  program):** a variable definition (any instantiated variable, constant or
  not), a function definition (bodies of templates and of members of class
  templates, implicitly defined members, generic lambda call operators), a
  **class completion** (specializations, their member classes), an explicit
  instantiation directive (declaration or definition, as a row at its place).
  **Tier 2 (the principle; no measured program yet):** every other memoized
  step: the specialization of a function's declaration, a default argument, a
  default member initializer, an exception specification, a constraint's
  satisfaction, an enumeration's definition.
- **`at`, `member`**: as today (the depth-0 declaration, and the class member
  in it), for rows raised by written code and for the frame "template body at
  parse". Absent otherwise: inside an instantiation the place is `via`.
- **`frame`**: the front end's list as proposed, a fact with no late/unsure
  judgement: depth-0 code; template definition body at parse; function body
  from the pending queue; function body made at once; variable initializer;
  default argument; default member initializer; noexcept-specifier; class
  completion; constant evaluation. Add: signature substitution; explicit
  instantiation directive.
- **`via`**: the instantiation that raised it (any target kind); none at
  depth 0.
- **`ctx`** (2 bits): potentially evaluated, constant evaluated, unevaluated.
  **`side`** (1 bit): raised inside a deduction, a substitution or a candidate
  check whose result may be discarded. **`defined`** (1 bit): the target's
  pattern had a definition at that moment.
- Whether the answer was cached, and what the front end then did, may be
  dumped; it is **not** compared.

The rule for the hook, to be applied mechanically: **wherever the front end
asks "is this instantiated / complete / evaluated yet" and would instantiate
if not, write a row, whatever the answer.** No verdict, no proof, nothing it
does not have at hand. Tier 1 is three such places and the directive.

### 3.2 4(a): no queue moment

Do not add the place where `via`'s body was first required. "First" is first
in the front end's order: the same luck as the anchor. The rows whose target
is that body carry the fact in a form that is the same for every schedule.

### 3.3 4(b): repeats

Keep the first row per `(target, at, member, frame, via, ctx, side, defined)`
and drop later equal ones. Equality does not need every repeat: a compiler
that acts on a request by a function of those fields does the same thing at
the repeat, and the action is idempotent (already made, already queued, or
ignored again). That argument needs `ctx`, `side` and `defined` in the key;
with the proposed four fields alone it is unsound (a later need of another
context would be dropped). If `ctx`/`side` cannot be had cheaply, keep every
row and measure. Slip drops, in addition, repeats inside one gap
(`at`-independent) by the same argument, so a harmless second need that moves
inside a gap is no difference.

### 3.4 4(c): what remains of the anchor record

Agreed: one truth.

- **Keep** `var_def_insts` as the **set** of instantiated variables the unit
  requires (add: required but not defined), with the facts about the entity:
  EXPLICIT, IMPORTED, EXTERN_DECL, and the start-up verdict. Readers: the
  gate (§4.1) and the finding's text.
- **Drop** from it `at` and `member` as "the" place, AFTER, MEMBER_AFTER,
  DRAINED, CHAINED, IF_USED (each is now a row's frame), and any meaning of
  the list's order. Say in the front end's spec that its definition order is
  nobody's start-up order.
- **Never build** the anchor choice, LATE_BODY, BODY_UNSURE, the inherited
  anchor.
- The old fields go in the same pin move that brings the log, not earlier:
  the interim rule (§8) reads them.

### 3.5 Grain, and the second user

- A **per-variable need list** is too small (hole 3, `class_moved`).
- A **digest of the instantiation sequence** is one schedule's output; Slip
  cannot map its keys, cannot say what moved, cannot narrow it; and an equal
  digest is the luck of point 6.
- The **request log at tier 1** is the smallest record that makes the claim
  true for every measured program.

Second users (our rule for asking): E1 stage 2 (the class-completion rows are
exactly the "K2 instantiation log" of the earlier design; `side_effect_
unplaced` becomes placed); every transform that moves written declarations or
includes (the depth-0 list is what tells a harmful move from a harmless one);
a transform that adds `extern template`. It is a verify-side record of the
judged image, not a plan-time proof.

## 4. The comparison in Slip

### 4.1 Gate

A unit is **order-sensitive** when, in either image, it has at least one
instantiated variable of static storage duration with a start-up action
(verdict dynamic, registered destructor, unreadable, or required and not
defined; EXTERN_DECL and IMPORTED count) **and** at least two start-up actions
in all, the ordinary ones of `<order>` included. With a single start-up
action there is nothing inside the unit to be ordered against.

### 4.2 Rule

In an order-sensitive unit, after key mapping:

- the depth-0 list (rows of written code and of template bodies at parse,
  each with its gap, the gap being the last ordinary start-up variable before
  `at`/`member`: the mapping already built) is equal, row for row;
- for every requirer key, its row list is equal; a requirer in one image only
  is a difference;
- (kept beside it, already in the specs) `<order>` is equal, and no derived
  unit or failed-attempt unit of the unit is one-sided or changed: in an
  order-sensitive unit the one-sided acceptances of step 3 and the non-emitted
  allowance do not apply. This costs nothing more and catches a request the
  hook does not see when it leaves a unit.

Any difference is finding **`side_effect_moved`** in the `<effects>` unit of
the `tu` group, naming the row, both gaps and the requirer. It refuses in
every mode and no tier waives it. Slip maps keys and compares; it holds no
C++ rule and no compiler table.

### 4.3 User's choice

The standard calls the order unordered. A user may accept the class by name
for a run (`unordered start-up order`, listed per unit in the report). Default
is refuse.

## 5. Log or coarse rule: the ruling

The coarse rule ("in such a unit any difference in its instantiations is a
finding") is sound only for differences that an existing record shows.

- Compared on **failed-attempt units with every one-sided acceptance off, and
  on all one-sided derived units, emitted or not**, it refuses
  `queue_{constexpr,variable}_added`, `queue_root_only`, `rounds_*`, every
  `same_gap_*`, `root_*__cand`, and round 0: each has a template candidate
  that fails, so an attempt unit in one image only. That is what "any
  difference" must mean to be sound against the `queue_*_added` forms.
- It is **blind** to `queue_*_moved` and every other written move (no unit
  differs; it would need the order of all written declarations), and to
  `class_moved` (a non-template candidate leaves no unit: `digest.md` §2.2
  records nothing of a candidate that loses, and says so as a limit). The
  record that would cure the second is "which candidates were checked, and
  what they asked for": a part of the log.

So: **the log is the rule.** The coarse rule is the interim (§8) and stays
beside the log as the third bullet of §4.2. The implementer's caution ("a
seventh item is likely") is right about lists of *kinds*; the answer is the
hook rule of §3.1 (every memo question is a row) rather than one more kind,
and S2 stated as a limit. `class_moved` is that seventh item, found from the
principle before the build.

A census on a user's codebase does **not** gate this choice: both rules have
the same gate and nearly the same price in right programs. It gates the
recording mode and the narrowing (§6).

## 6. Price in right programs, and the census (question 3)

### 6.1 What changes the log without changing behaviour

- **A candidate gained or lost by lookup**, template or not, whose check asks
  for a class, a body or a variable: rows added. This is the ordinary effect
  of the migration (`right_gap`, `root_var__cand`).
- **A using-directive or a requalification that changes a found set**: the
  same thing by another route. A requalified name that resolves as before
  changes nothing.
- **Candidates met in another order** in one overload resolution (associated
  namespaces enumerate differently): rows exchanged inside one expression.
- **Inserted declarations** (forwarders with bodies): rows added. Aliases and
  using-declarations ask for nothing.
- **Reordered includes or declarations**: the depth-0 list changes broadly.
- From `DIFFERENCES.md`, refused although right: `right_gap`, `expl_extern`,
  `extern_out_cls_d_{first,mid,end}`, `root_var__cand`, `root_var__move`,
  `extern_inl_cls_mv_need`, `sw_*_after`. Accepted where the anchor refused:
  `sw_*_right`.

All of it is paid only in order-sensitive units. Measured on LLVM (clang's
`llvm.global_ctors`): 0 of 148 units of lib/Support at C++17 and C++20; 1 of
300 sampled units of all LLVM, with one variable, so not even gated by the
"two actions" clause unless an ordinary one stands beside it. And no real run
has changed an instantiation record yet. On LLVM the rule may be as strict as
it likes. LLVM bans static constructors; other codebases do not.

### 6.2 Census, before the build

On lib/Support, the SupportTests closure and the 300-unit sample, C++17 and
C++23, pre-image and migrated image; then a user's codebase with the same
script:

1. **Gated share**: units with an instantiated start-up variable by the front
   end's verdict; of those, with two or more start-up actions. Beside it the
   same count from clang's `llvm.global_ctors`; list every disagreement (a
   verdict defect, or an "unreadable").
2. **Difference share**: units (all, and gated) where the migration changes
   anything on the instantiation side: one-sided or changed derived units,
   unmatched attempts (the interim rule's refusals); and, from the front end's
   dump once it exists, units whose logs differ, and whose logs differ after
   the narrowing of §6.3.
3. **Log size** (front end): rows per unit, total and after dropping repeats,
   split by target kind (variable, function, class, tier 2); bytes; wall and
   peak memory against the same parse without the log; on the libstdc++
   all-headers unit and 20 heavy LLVM units.
4. **Separation**: the mapped per-requirer logs of every pair in `order`,
   `anchor`, `late`, `moments` and of `class_moved`, A2 to A6: no pair may be
   "equal log, exit changed with either compiler". This is run on dumps before
   any Slip code.

### 6.3 Stop values

- **Recording mode.** Log always on if it costs at most 3% wall and 5% peak
  memory. Otherwise opt-in: Slip turns it on for order-sensitive units only
  (the gate needs no log), parsing those again; at 1 in 300 that is free.
- **Narrowing.** If the rule's refusals cost more than **0.5 point of moved %
  of owned, or more than 1% of units**, on any corpus or on a user's codebase,
  narrow by **reach**, in Slip, with no C++ in it: a differing row counts only
  if its target reaches, over the rows, an instantiated start-up variable, or
  was never instantiated in the unit although its pattern has a definition
  (unknown reach, counted). This needs one more assumption (a schedule keeps
  the relative order of the remaining items when unrelated ones are removed;
  true of queues, stacks and depth-first) and is therefore not built before
  the stop value asks for it.
- If the price is still above the stop value after narrowing: to the user
  with the numbers, as §4.3's named acceptance for the residue. No kind table.
- **Row shape.** Any pair of item 4 with an equal log and a changed exit
  stops the build: the row is missing a field, or S2 fails for a tier 1
  target; decide which before going on.

## 7. The alternative: a stated limit and a warning (question 4)

Not recommended.

- The requirement is unchanged behaviour of the built program, and g++ is
  deterministic here. "Unordered" describes the standard, not the binary.
- The evidence is hand programs, but `class_moved` needs no trick: one plain
  overload in the new namespace that takes a class template specialization,
  and a registry-style template static. Old code with self-registering
  statics is the case where a silent change costs most and is found last.
- The price is confined to order-sensitive units, and measured as nil on
  LLVM. A limit would give up correctness to save nothing measured.
- A warning in a report of a ten-million-line migration is not read.

What is taken from it: the class is separate, named, and the user may accept
it (§4.3); and S2 and name-dependent layout *are* stated limits.

## 8. Interim, and what to stop (question 5)

Until the log is at Slip's pin, in an order-sensitive unit (gate from the
list, the verdict and `<order>`: all built):

- **I1.** Any one-sided or changed derived unit (emitted or not) and any
  unmatched failed-attempt unit is finding `side_effect_unplaced`: the
  acceptances of one-sided attempts and the waivers of the outcome tier do not
  apply to this unit.
- **I2.** `<order>` differs: already a finding.
- **I3.** The list as read today differs (entries, order, first gap, plain
  flags): finding. Kept only because it is built; it is a signal, and an
  equal list proves nothing.
- Findings by flag alone that are already built (IF_USED, EXTERN_DECL as
  undecidable) stay until the log; build no new one.

Known to be accepted in the interim, and written into the limits section as
such: `class_moved`; and images that move written declarations where the first
need stays (`mix_*`, `queue_*_moved`, `nondep_*`, `unsure_after_late`,
`root_*__move`, `sw_*_wrong` where no flag catches it). The migration moves no
declaration; `class_moved` is the real gap until the log.

**Stop building now**: LATE_BODY, BODY_UNSURE, the inherited anchor, the
anchor choice, any comparison that prefers one need over another, any
compiler-specific table, any new flag. **Keep**: the reading of the list, the
verdict, the gate, the gap mapping (`at`/`member` to the last ordinary
start-up variable), the dump. The gap mapping and the key mapping are the
whole of Slip's share in the final rule.

## 9. Acceptance (question 6)

One property over all folders, checked with both compilers at C++17, C++20 and
C++23: **no pair is accepted whose exit value changes with g++ or clang.**
Then by name:

- **Refused, by `side_effect_moved` naming the row of §2.4**: `order` (6),
  `anchor` (`da_*`, `dc_*`, `cc_*`, `sw_*_wrong`, `expl_move_*`, `expl_cand_*`,
  `oocdef`, `nested_sa`, `nonconst_cross`, `chained*`), `late` (the 19 and
  `ifu_fn_root`, `ifu_fn_root_ctl`), `moments` (`unsure_after_late`, `mix_*`,
  `rounds_*`, `queue_*`, `nondep_same_gap`, `nondep_gcc_moves`),
  `class_moved`.
- **Accepted**: `order/ctl`, `late/place_*`, `moments/kind_*`,
  `nondep_plain_ctl`, `anchor/sw_*_right`, `nested_body`, `da_sizeof_*`.
- **Refused although right, each pinned as a known refusal** so that later
  narrowing shows as a change: `right_gap`, `expl_extern`,
  `extern_out_cls_d_*`, `root_var__cand`, `root_var__move`,
  `extern_inl_cls_mv_need`, `sw_*_after`.
- `anchor/iu_*` and `collision` stay E1's rows.
- Interim rows (I1): every wrong pair whose images differ only in the
  namespace name and that has a template candidate; `class_moved` as a
  recorded known acceptance.

**New programs that attack the rule** (aim: equal log, changed exit):

- **A1 `class_moved`** (§2.3) and its forms: the class is asked for through a
  reference parameter, a base, a return type, `sizeof` in a default argument.
- **A2 signature moved**: a template candidate that deduces, loses on rank,
  and whose specialization is also formed later in both images; its signature
  holds `decltype(af<T>())`. Equal tier 1 log expected: decides tier 2
  "declaration specialization".
- **A3 default argument in a check**: a dropped candidate's
  `decltype(f<T>(x))` uses `f`'s default argument, which names the variable;
  the same default argument is used later in both images.
- **A4 exception specification / satisfaction**: `noexcept(g<T>())` in a
  dropped candidate's signature, or a concept whose check makes `af<T>()`,
  cached by a later use (C++20, C++23).
- **A5 extent**: a candidate that fails at one parameter and names the
  variable in a later one, in both orders, and one that fails on a
  non-dependent conversion first: do g++, clang and the front end substitute
  equally far? Measures S2.
- **A6 folds**: a need only reachable through something one compiler tries by
  itself (a constexpr function in an initializer it tests for constancy, a
  body it makes for a discarded branch). Measures S2.
- **A7 `thread_local`** instantiated variable with a dynamic initializer, and
  a function-local static in an instantiated body: confirms they need no gate.
- **A8 destructor only**: a constant-initialized instantiated variable with a
  registered destructor, moved; observed at exit.
- **A9 implicit members**: an ordinary class whose implicit constructor calls
  an instantiated one; a dropped candidate asks for the implicit member first.
- **A10 lambda in a check**: `decltype([]{ return X<T>::m; }())` in a dropped
  candidate (C++20).
- **A11 vtable**: side work that makes a class's virtual members required.
- **A12 spelling**: one program, three spellings of the namespace: does either
  compiler's order follow the name? Measures S4.
- **A13 candidate order**: two dropped candidates in one call, met in another
  order after the move. Expected: refused, both compilers unchanged; counts
  the price.
- **A14 two units**: a second unit begins to instantiate the variable;
  confirms the emitted rule covers the cross-unit case and that the
  "two actions" clause loses nothing.

## 10. Residual risk

1. **S2.** A request g++ makes and our front end never makes is invisible to
   the log, to the coarse rule and to the gate itself (a variable only g++
   instantiates). It is the one soft assumption, it is a property of the
   front end, and only differential programs (A5, A6) bound it.
2. **S3.** That `frame`, `ctx`, `side`, `defined` and the entity's own
   properties are every input a schedule reads. Argued from the measured kind
   tables; a counter-example would be two requests equal in all fields that
   one compiler treats differently.
3. **Tier 2 unmeasured.** A2 to A4 may show wrong programs with equal tier 1
   logs; then tier 2 targets are built, by the same hook rule.
4. **The front end's own behaviour in `class_moved`** is inferred (it makes
   constexpr bodies at once and matches clang in 196 pairs); not run there.
5. **Price on a user's codebase is unknown.** If static constructors in
   templates are common there, the unnarrowed rule may refuse much; the
   narrowing of §6.3 is designed and not built, and carries one more
   assumption.
6. **Volume.** With class completions as rows the log is the unit's whole
   instantiation dependency graph. Unmeasured; opt-in recording is the way out
   and costs a second parse of order-sensitive units.
7. **Name-dependent layout and link order** are outside any front-end record.
8. The interim accepts `class_moved`.
