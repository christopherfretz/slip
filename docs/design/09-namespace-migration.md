# 09 — The namespace migration: milestone M4, from today's code to the LLVM run

Status: **design, revision 1 (2026-11-28)**, after review 1 of 09
(`.build/design-m4/review1-findings.md`, shapes `s01` to `s13`; §19
lists what changed). It is the native design of
`relocate_namespace` and the one specification of the requalification
rules that the native transform and the L2 library of
08 (`08-transform-api-v1.md`, on the branch `des/api-v1` and not yet
on `main`) share. Nothing here is built. Where this
document and a file under `spec/` disagree, `spec/` describes what is
built and this document says what a package will change.

Every statement is marked by its section: §1 lists what is **decided**,
what is **rejected** and what is **open for the operator**. Facts about
Kiln are at the pin `040bc36bf`; facts about 08 are about its revision 4
(`des/api-v1` at `230c289a`), whose §6 is a banner pointing here.

Names used throughout: the run moves the owned part of the root
namespace `legacy` to `acme`. On the stand-in, `legacy` is `llvm`.

Changes marked "(WP-178 ruling N)" settle the six places where the
fixture package WP-178 found two readings; §20 lists them.

## 1. The decisions

### 1.1 Decided

| | Decision | Where |
|---|---|---|
| D1 | The user runs **`slip migrate`**: a native transform in `slip_refactor`, driven in **rounds**. Round 0 surveys and edits nothing; round 1 plans under a **basis**; later rounds exist only to take in pins. | §3 |
| D2 | **Basis-proved planning.** Everything a map job cannot know alone is a fold of per-observer **raw facts**: facts never depend on a decision (the stay set, the policy); the fold applies S1–S7 to them. The result is frozen in a content-addressed basis, sharded by file, that lists the observers folded. Map jobs write **definite claims** under a named basis; reduce recomputes the fold from the round's own shards and refuses the round (`basis_stale`) if it differs or an observer is missing. No guard is resolved in reduce on the native path. | §3.3 |
| D3 | **The unit that moves or stays is a namespace-scope member declaration.** Members of a class go with the class. | §4 |
| D4 | **What stays** is computed, never matched by text: dependency entities over every observer (S1), entities never defined in the plan (S2), the user's list (S3), functions ADL would lose (S4), collisions with the destination (S5), pins (S6), and what is tied to a staying primary (S7). | §4 |
| D5 | **A block is split in place.** The block's name token is renamed; each run of staying members is wrapped where it stands with a close and a reopening. No declaration's bytes move. | §5 |
| D6 | **Insertion** enters the edits format as a claim kind (M4 needs it for the wraps and the paired directive). One format, shared with 08. | §5.4 |
| D7 | **One rule set, R1–R12 and U1–U4,** for what is written at a use. It builds on 08 revision 2's R1–R9, corrects them, and takes in every rule finding of 08's second review (§15 lists each). | §6, §7 |
| D8 | **Qualification is per use.** A use of a staying entity from moved code is written `legacy::X`. Slip adds no directive, alias or using-declaration to the destination namespace. | §6.3 |
| D9 | An owned `using namespace legacy;` is **kept and paired** with `using namespace acme;` when it is needed and provably harmless; otherwise the uses are qualified. | §7 |
| D10 | **Macros:** tier 0 and 1 are edited; tier 2 is edited **at the definition** when every expansion in every observer votes the same bytes (reduce's unanimity, no separate fact); everything else is refused and reported **per macro**. | §9 |
| D11 | **Generated files are never edited as source.** Slip plans the edits they need as *derived edits*, uses them to verify, and checks the user's generator patch against them token for token. | §10 |
| D12 | A refusal names the **pin set** that would make its site need no edit. `--on-refusal report` (the default) stops with the work list; `--on-refusal pin` adds the pins to the basis and runs another round. | §11 |
| D13 | The run **declares** one namespace rule, the `kept` list, the files and the existing lists, and nothing else: no `changed`. Every requalified name carries a spelled obligation. | §12 |
| D14 | Three gaps in the trusted base are on the critical path and are designed together: **added qualification on a dependent name** (G-dep), **a pattern's found set that differs while every instantiation selects the same** (G-pat), and **an edited argument that is also stringised** (G-str). | §12.3 |
| D15 | The LLVM run is a **ladder** of four rungs; the milestone is rung 3: the 2,779 observers under `llvm/`, with ADT, Support and Demangle read-only. clang is not in it. | §13 |
| D16 | Claims and facts are stored once per **distinct content of a file's result**, not once per observer. Nothing in the design is observers × sites in memory. | §14 |

### 1.2 Rejected

| | Rejected | Why |
|---|---|---|
| X1 | Guarded decision lists resolved in reduce, for the native path (08 §6.2). | A requalified name would be up to 16 variants per reference times 10⁸ references; reduce would have to hold the variants for every site until every guard is decided. The basis costs one more map pass and keeps reduce what `spec/edits.md` §5 says it is. The L2 path keeps its lists; the two must give one edit set (§15). |
| X2 | `using namespace legacy;` (or using-declarations, or aliases) written inside `acme` to keep old spellings working. | `acme` is shared with the company's code. A directive there changes lookup for every user of `acme`, for good. Offered only as a user-written *bridge* (open question O3). |
| X3 | Moving the staying members out to a new block elsewhere in the file. | It changes declaration order, the point of declaration of everything after, and refuses on any `#if` between. Review 1 MF5. |
| X4 | A destination set over every observer of the run (08 R5). | In the real case `acme` holds most of the company's identifiers: a use would be qualified because of a header its file never sees, and unrelated code would change the edit set. The set is per file (R5). |
| X5 | Predicting, in the plan, every overload-resolution change caused by a function arriving in `acme`. | It is overload resolution in an imagined program. The digest proves each call; the plan checks what is cheap and exact (R11) and the verifier reports the rest by call site. |
| X6 | Editing generated files in place, or leaving them in `legacy`. | The build writes them again; and code left in `legacy` that names moved types pins the core of the codebase (§10). |
| X7 | Deciding "stays" by a name pattern (`DenseMapInfo*`). | Text. The rule is the trusted base's definition of a dependency entity. |

### 1.3 Open for the operator

| | Question | Default taken here |
|---|---|---|
| O1 | `--on-refusal`: stop with the work list, or pin and continue? | `report`. A pin can cascade (§11.3); a person should see the first list. |
| O2 | Which **configurations** does the real migration cover? Code inside `assert(...)` and `LLVM_DEBUG(...)` is not parsed in a release build, so it is not edited and not proved (§9.4). | LLVM milestone: the corpus's Release configuration (rung 3); a second database with assertions is rung 4. For the real codebase, every configuration that ships. |
| O3 | A **bridge header**: may the user supply declarations in `acme` (`namespace acme { using legacy::Status; }`) that the rules then treat as existing, so that fewer uses are qualified? The safe form is a **pre-image bridge**: the user adds the header before the run, it is a resident like any other, and the rules need nothing new (this is also the offered repair for the bitmask-enum operators of §11.1). | Not written by Slip in M4. Per-use qualification is always right. |
| O4 | Entities **declared in owned code and defined in no observer** stay by default (S2). Right for a dependency's functions redeclared by hand; wrong for dead declarations, which then keep the old name. | Stay, listed in the report; the policy file can say `moves`. **Answered (operator, 2026-11-28): stay.** Revisit if WP-192's survey shows the dead-declaration kind is common. |
| O5 | The new root's name on the stand-in. | `mason`: a namespace LLVM does not have. Rung 1's variant 1p plants a populated destination with the known hazards: an `operator==`, a greedy operator template, `swap`, `to_string` and `hash_value` templates, and a customisation-point object. |
| O6 | Is clang, as a *user* of the moved namespace (`using llvm::StringRef;` inside `namespace clang`), wanted as a fifth rung? It adds 1,264 observers. | Not in M4. |

## 2. Terms

- **Rule root**: `legacy`. **Destination**: `acme`. The rule is
  `relocate legacy => :: acme` of `spec/verify.md` §2.1: nested
  namespaces map structurally (`legacy::a` to `acme::a`) and namespaces
  merge.
- **Unit of movement**: a declaration that is a member of a namespace
  under the rule root, at namespace scope. A class with everything in
  it is one unit. An out-of-line definition (`void legacy::C::f() {}`)
  belongs to the unit of the entity it defines.
- **Mover**: a unit whose entity is owned and not in the stay set.
  **Stayer**: a unit whose entity is in the stay set (§4).
- **View**: the part of a namespace that one side holds. After the run
  `legacy::a` is the stayers' view and `acme::a` the movers'. A view
  exists in a translation unit iff a member of it is declared there
  (`spec/verify.md` §2.1).
- **Post-image home** of an entity `E`, `home(E)`: its enclosing
  namespace path with the rule applied iff `E`'s unit is a mover.
- **Context** of a place `p`, `ctx(p)`: the unit whose declaration
  holds `p`; for a place in an out-of-line definition, the unit of the
  entity defined. The context **moves** iff that unit is a mover. A
  place at global scope, or in a namespace outside the rule root, has a
  context that does not move.
- **Observer**: one command of the compilation database
  (`spec/model.md`). **Fact**: something a map job records that does
  not depend on the transform's decisions. **Basis**: the fold of all
  facts plus the user's policy, content-addressed.
- **Resident**: an owned entity that is already under the destination
  before the run. It does not move and is not a stayer; the verifier
  knows it through `Declared.existing` and `existing_local` (WP-144:
  mapped = owned && !existing). A resident's context does not move.
- **First identifier** of a written name: the name itself if it is
  unqualified; the first component of its qualifier if it is qualified
  without a leading `::`; nothing if it starts with `::`. It is the one
  part of any name that unqualified lookup resolves.
- **Closure** of a namespace `D`: `D`, its inline namespaces
  transitively, the namespaces nominated by using-directives in any of
  those, and their closures.
- **Capture set** of an owned file `F`, `capture(F)`: the identifiers
  that must not be left as a first identifier in `F` (§6.2).

## 3. The command and its plan

### 3.1 What the user runs

```
slip migrate --db build/compile_commands.json [--db build-asserts/compile_commands.json]
             --owned src --owned include/mine  --readonly third_party  --rebuilt build/gen
             --from legacy --to acme
             --policy migrate.policy
             --on-refusal report|pin
             --store .slip  -j N
```

- `--db`, one or more: every command is an observer. Two databases are
  two configurations; nothing else distinguishes them (§9.4).
- `--owned`, `--readonly`, `--rebuilt`: `spec/edits.md` §2.1, unchanged.
- `--from`, `--to`: one rule per run. `--to` may name a namespace no
  observer declares.
- `--policy`: a file of entries, each naming **an entity**, never a
  pattern over text:

  ```
  stay   legacy::hash_value(const legacy::Mine &)      # S3: an ADL hook kept on purpose
  stay   legacy::compat::*                             # every member of a namespace
  moves  legacy::dead_decl()                           # overrides S2
  adl-hook serialize                                   # adds a name to S4's list
  ```

  These three kinds are all there are (WP-178 ruling 4: revision 1's
  `allow-overload` is withdrawn; S5 says why). A line of any other
  kind is an input error of the run (status 3, `slip: policy: <line>:
  unknown entry`), found before round 0.

  An observer with an error diagnostic is an error of the fold (status 3,
  `slip: observer <file> has errors`, naming each such observer and its
  first error): its facts may miss uses, and folding it silently would
  either pin too much or miss a stayer (WP-175 re-check, ruled
  2026-11-29).

  An entry that names nothing in any observer is an error of the run
  (status 3, `slip: policy: <entry> names no entity`), found in round 0. `<entry>` is the whole entry line as
  written, trimmed (`stay legacy::does_not_exist()`), not the name alone.
- Subcommands: `slip migrate survey` (round 0 alone), `slip migrate
  plan` (to the edit set and the report), `slip migrate apply`, `slip
  migrate verify`. `slip migrate` with none runs them in order and
  stops where §11 says.

### 3.2 Rounds

| Round | Map job per observer | Reduce | Result |
|---|---|---|---|
| 0 **survey** | parse; write the **facts** section; no claims | fold the facts to basis B₀; write the survey report (§11.1) | `basis.0`, the pre-checks of §13.2 |
| 1 **plan** | parse; write facts again and **claims under B₀** | fold the facts and compare with B₀ (`basis_stale` if different); reduce the claims (`spec/edits.md` §5) | the edit set, the derived edits, the refusals with their pin sets |
| r > 1 **pin round** | as round 1 under B₍r−1₎, only for observers whose shard **consulted** a changed basis entry; a lookup that found *no* entry ("this key is not in the stay set") is recorded as consulted too, since a pin turns exactly those | as round 1 | the same; ends when a round adds no pin |

Round 0's parse is the census parse the workflow already has (WP-166):
`slip migrate survey` writes the census record too, so the survey costs
no parse the user would not have run. Survey shards are keyed by the
observer's inputs and not by the policy: changing the policy file
re-folds and re-plans, and does not re-survey. That holds because the
facts are raw (§3.3).

`spec/edits.md` §8 has rounds (`map.<r>`); this is their first use with
more than one.

### 3.3 Facts and the basis

A map job cannot know, from one translation unit:

1. whether an entity it sees declared in owned code is a dependency
   entity in **another** observer (a forward declaration of a
   dependency's class; `spec/verify.md` §9.2, the two-observer hole);
2. whether an entity is defined anywhere in the plan (S2);
3. whether an identifier it leaves unqualified is declared in the
   destination in another observer of the same file (R5);
4. whether a namespace alias reaches staying entities elsewhere (U3);
5. whether a namespace block it sees whole has, in another
   configuration, a member that stays (§5.2);
6. what the user's policy pins.

Each is answered by folding **raw facts**. A raw fact is a function of
one translation unit and the run's rule (`--from`, `--to`, the file
classes) and of nothing else: not the stay set, not the policy, not
another observer. Whatever depends on a decision is computed in the
fold. (Review 1, MF2: revision 0's block, alias, directive, collision
and capture facts were filtered by "moves" and so were not facts.)

| Raw fact | Per observer (stored per file blob, §14.2) | The fold computes |
|---|---|---|
| ownership | the `made` and `fixed` lists of WP-150, as they are | S1, with WP-150 stage 3's join |
| defined, declared-only | keys of owned entities with external linkage that this unit defines; that it declares and does not define | S2 |
| members | per owned namespace opening under the rule root: its file offset, its member units' keys in order with their byte extents, the directives and `#include`s at member level, whether a skipped group lies at member level | the disposition of each block (M1, M2 or M3) and the runs |
| primaries | per owned specialisation, deduction guide and explicit instantiation: its primary's key | S7 |
| signatures | per owned non-member function under the rule root: the associated classes and enumerations of its parameter types (by the language's rule), by key | S4 |
| adl-uses | callee keys of uses found by ADL alone, per-specialisation rows of read-only templates included, each with the associated entities' keys (for an operator expression, Slip's computed set; a use whose set is unknown, R6b, carries none and holds nothing under S4 (b)) | S4 (b); R6a |
| names | per owned file: the first identifiers it writes that are not found in a local scope, each with the namespaces of the contexts that write it; per namespace under the destination root or its closure that this unit declares: the identifiers declared there, each with its kind (namespace, function with key, *greedy template*, other) | `capture(F)`, `opcapture(F)` and `opcapture_all(F)` (§6.2) |
| root-entities | identifiers and keys of entities declared under the rule root here, and the first identifiers written in contexts whose chain already holds the destination | arrivals (R11); collisions (S5: functions by key, everything else by name) |
| shadows | scopes other than the global namespace that declare the rule root's or the destination's identifier and enclose a place in an owned file | (c5) |
| existing | keys of owned entities already under the destination: program-wide by key, local by key and file (WP-144's two classes) | the residents; `Declared.existing` |
| directives | per owned using-directive nominating a namespace under the rule root: its position and scope; the keys reached through it; up to 8 keys of members of the nominated namespace declared before it, and whether there are more; `reached_unkeyed` and `before_unkeyed`, set when a reached unit or a member declared before it has no key (`spec/migrate.md` §4.4; WP-192 review, WA3). And **one table per translation unit**, built in one pass: every identifier token that some destination-closure namespace declares here, by position, with its file, tier and class (declaring name; found in a local scope; reference, with referent key; dependent) | U1's decision per directive: a directive's row is a position into the table (one pass per unit, not directives × tokens) |
| macro-names | per macro definition: the body tokens that name the root or an entity under it, per expansion the referent's key | the macro audit of the survey (the *edit* is decided by reduce, §9.2) |
| aliases | per owned namespace alias whose target is under the rule root: the keys reached through it, credited to every alias on the chain (`namespace L2 = L;`), and `reached_unkeyed`: set when any unit reached through it has no key, which no key list can carry (`spec/migrate.md` §4.4; WP-175 re-check l, WL1; WP-192 review, WA3 and WA4) | U3 |
| uncovered | owned file ranges this unit did not parse, by cause; within them, by raw token, the identifiers of root-entities and of edited macros | intersection over observers; §9.4 |
| strings, rtti | owned string literals spelling the root; uses of `typeid(...).name()`, of `dlsym` and its like with a literal, of `__PRETTY_FUNCTION__` | the report only |
| observer | the observer's identity, and whether its preprocessing completed | the basis's list of observers |

There is no macro fact: a tier 2 edit is decided by reduce's unanimity
over expansions (§9.2).

The **basis** is the fold, the policy and the rule, in canonical
bytes. It is **sharded by owned file** (one content-addressed part per
file with a non-empty entry, plus one part for the stay set), and a
root that names the parts by digest:
`H("slip.migrate.basis.v1", rule, policy, observers, parts)`. It holds:

- the **stay set**: entity keys with a reason each (§4), sorted;
- per owned file: `capture(F)`, `opcapture(F)`, `opcapture_all(F)`
  (§6.2, R6b's interims), the dispositions of
  its blocks, the decisions for its directives and aliases;
- the residents;
- the pins of earlier rounds;
- **the list of observers folded**. A round whose shards do not cover
  exactly that list has no edit set (`basis_stale: observer <o>
  missing`); an observer whose preprocessing did not complete counts
  as reading every owned file, so every per-file fold that could
  depend on it is undecided and the round fails, naming it. A failed
  observer is repaired or taken out of the database by the user, never
  skipped by the tool.

Its size is proportional to what is exceptional (stayers, conflicts,
mixed blocks), not to the code. A map job of round ≥ 1 maps the stay
set and loads the parts of the files it reads, and every claim it
writes is a function of its own unit and the basis.

**The proof that the basis was right** is in the same round: each map
job writes its facts again (they are a by-product of the parse it is
doing), reduce folds them, and if the fold is not the named basis the
round has no edit set: `basis_stale: <first differing entry>`. So an
edit set exists only under a basis that the very parses that produced
its claims confirm. The basis is not trusted base: a wrong basis gives
a wrong plan, and `slip verify` reads no basis.

### 3.4 What a map job writes

Under basis B, per observer:

1. **facts** (as above);
2. **claims** (`spec/edits.md` §4), each with the entity it serves as
   subject: `replace` for a renamed block name, a requalified name, a
   retargeted directive or alias; **`insert`** (§5.4) for the two halves
   of a wrap and for a paired directive; **`keep` at every written
   reference a rule examined and left alone**, when the reference's
   referent, context or first identifier is of interest to the rule
   (under the rule root, or declared in the destination's closure);
   `refuse` with a reason and a **pin set** (§11.3);
3. **derived claims**: the same, for places in rebuilt files (§10),
   in a section of their own that reduce keeps apart;
4. **reports**: uncovered ranges, strings, notes.

**No silent non-voters** (review 1). If an observer wrote nothing where
it wanted the bytes kept, another configuration's `replace` at the
same bytes would be unanimous among those who spoke, and would win
over a reading nobody recorded. So "keep" is a vote. The cost is
bounded by §14.2: a header's `keep` claims are in its blob, stored
once however many observers include it. References that the rule has
no interest in (neither end under the rule root, first identifier not
declared in the destination) write nothing: no edit of this run can
land on them.

### 3.5 What reduce does

`spec/edits.md` §5, unchanged in kind: sites collapse by `(file, lo,
hi)`; unanimous `replace` is live; disagreement is `divergent`; a
`refuse` wins its site. Three additions, each a package:

- the fold and the `basis_stale` check (§3.3);
- insertion sites and their order (§5.4);
- **reading each distinct claim blob once** (§14.2): a header's claims
  are the same bytes in every observer that includes it in the same
  context, and are stored once.

Because every claim is definite and every examined site has a vote,
thousands of observers agreeing about a shared header is the existing
unanimity rule. A disagreement is then either two configurations
seeing different code at one place, or a defect in a rule; both are
reported at the site with both readings, as today, and neither is
applied.

## 4. What stays

A unit **stays** iff its entity is in the stay set of the basis.
Everything else that is owned under the rule root moves.

| | Stays | From |
|---|---|---|
| S1 | **A dependency entity in any observer.** The definition is `spec/verify.md` §2.1, used as it is: declared in a read-only file (per inclusion); named by a token spelled in a read-only macro body; an explicit or partial specialisation, or a deduction guide, of a dependency's template; an entity with C linkage declared in a rebuilt file. The fold of `fixed` makes it true in every observer once it is true in one. | ownership fact |
| S2 | **A function or variable with external linkage that owned code declares and no observer defines**, and that is not a builtin, deleted, defaulted or pure virtual. Its definition is in a binary Slip does not see, or nowhere. Moving it would change a symbol nobody rebuilds. (O4.) **A class member** (WP-175 review, SF2) is not a unit: S2 on a member holds **its class's unit** (§2) iff the member is virtual (the class's vtable names it), or some observer **uses** it: a reference, a call, its address, or an implicit call (a copy, a conversion, a destructor). A non-virtual member that no observer uses is a symbol nobody needs, so it stays out of the stay set: the C++03 idiom `private: C(const C &);` does not pin `C`. A static data member follows the same rule. A unit whose use record is incomplete for that member counts as using it. An observer whose use record is incomplete counts as using **only the declared-only members it saw**; incompleteness is never pooled across observers (WP-175 re-check, SF2'). A use in an unevaluated operand (`sizeof`, `decltype`, `noexcept`) counts as a use: conservative, ruled 2026-11-29. The use record is Slip's scan, cross-checked against Kiln's odr-use bit per translation unit (WP-217, `spec/migrate.md` §2.2 kind 6): a member Kiln marks used that the scan placed nowhere is recorded as used in the main file (the fold takes the union, so the stay decision is the same), and a scanned use Kiln does not mark is counted, not dropped. A member of a class template's instantiation (implicit or explicit) holds **the primary template's unit**, never the instantiation's (W4): `t.m()` on a `TT<int>` pins `TT`. | declared-only fact; for a member, the used-declared-only fact |
| S3 | **The user's list.** | policy |
| S4 | **An owned function that ADL would lose.** For an owned non-member function `f` in namespace `n` under the rule root, and a set `A` of classes and enumerations under the rule root, ADL finds `f` post-image through `A` iff some `a` in `A` has `home(a)` equal to `f`'s post-image namespace (**the namespace of an associated entity**, inline namespaces counted with their parent; "on the same side" is not enough: review 1, `s10`). `A` **holds** `f` iff moving `f` would leave no such `a` and staying leaves one. `f` **stays** iff one of: **(a) by signature:** `f` is an operator function or literal operator, or a function named in the policy's `adl-hook` list (default `begin`, `end`, `get`, `swap`, `hash_value`, `to_string`, `size`, `data`: names looked up with no written reference), and it is held by the `A` that ADL associates with its parameter types (the language's rule: the type itself; through pointers, references, arrays and function types; its template arguments; its bases and enclosing class; for a specialisation of a **dependency's template**, that template's namespace, which stays); **(b) by use** (WP-178 ruling 1): `f` has a recorded use found by `Adl` alone (per-specialisation rows of a dependency's templates included, R1) and is held by **that use's** associated classes and enumerations. The use's set and not the signature's, because ADL searches what the arguments associate ([basic.lookup.argdep]/3), and a parameter can name less: `template <class T> int hook(const T &)` has an empty signature set, and so has `f(int)` called with an enumeration. One holding use is enough. The other uses of an `f` that stays are then R6a's: qualified where they can be edited, refused where they cannot (R1). If both would find it, or neither (`operator<<(std::ostream &, int)`: ordinary lookup only), it moves, and a use it then loses is R6b's refusal. A **hidden friend** needs no rule: it stays or moves with its class. | signatures and adl-uses facts; iterated to a fixed point with the stay set |
| S5 | **A mover that collides** with what the destination already declares in some observer (a dependency's entity, or a resident). **A function is matched by key against functions** (name and signature as 03 §2 keys them, the mover's key taken under the rule and the stay set: another overload of the same name is not a collision; review 1, MF4) **and by name against whatever is not a function** (an object, a type, a class template, an alias: `acme::f` the object and a moved `f()` are "redefinition as a different kind of symbol"); everything else by name; a namespace never collides (namespaces merge). **A unit collides by every name it declares in its namespace, the hidden friends of its classes included**: a friend function is a member of the namespace although lookup does not see it there. Reported as `collides`. WP-144 says a collision between an existing and a moved entity across observers is not verified, so the plan must not make one. **No policy entry overrides S5** (WP-178 ruling 4; `allow-overload` is withdrawn). The key is what the language lets coexist ([basic.scope.scope]/4): two function templates that differ in their head, a constraint or the return type have different keys and were never a collision, so the entry had nothing to allow there. What S5 does report is one entity declared twice: a redefinition where one translation unit sees both, a breach of the one-definition rule where two do, and in neither case something the trusted base verifies. The mover stays and its uses are requalified to `legacy`; the other repair is a rename by hand before the run. **The destination path itself** (WP-193 fix round 2, WB2): `--to` and each of its prefixes must name **a namespace or nothing** in every observer. A class or class template, a typedef or alias, a variable, a function, an enumeration or an unscoped enumerator, a concept, a using-declaration or a namespace alias that the prefix's last component names in its parent's scope (a dependency's `struct acme`, `acme::v2` with a `struct v2` in `acme`), or a namespace of that name reached through an inline or unnamed namespace, makes every opening the plan writes ill-formed or a change of lookup, and no stay cures it: the run refuses **at the rule, before any edit**, with `to_not_namespace`, naming the prefix, what it is and where (`spec/migrate.md` §4.6). (Through an unnamed namespace, clang shows that `namespace acme {` at global scope declares a second `::acme` beside the one in the unnamed namespace, which an unqualified `acme::` then finds ambiguous; it does not extend it. Fix round 3, N-C4.) A **block-scope** function declaration or `extern` variable enters its innermost enclosing namespace (`spec/edits.md` §9.5, `name_taken`) and counts there (fix round 3, WC2); a local class, an ordinary local variable or a block-scope using-declaration does not. **A `--to` component that is an object-like macro** (a dependency's ABI-versioning `#define acme acme_v2`, a `-Dacme=…`, an empty `#define acme`) in effect at an opening the plan rewrites, in some observer, makes the renamed opening open the macro's expansion: the run refuses at the rule with `to_is_macro`, as `rename`'s `name_taken` does for a macro (fix round 3, WC1). A function-like macro, or one defined only after the last rewritten opening, does not expand there. | root-entities and names facts |
| S6 | **Pins** from refusals of earlier rounds (§11.3). | basis |
| S7 | **What is tied to a primary.** An explicit or partial specialisation, a deduction guide and an explicit instantiation of an **owned** template stay iff the primary stays (for any reason S2 to S6), wherever they are written. (Those of a dependency's template are S1 already; they are tied to the template, never to the type they are for: `DenseMapInfo<Mine>` stays in the old root whether `Mine` moves or is pinned, and `std::hash<Mine>` is not under the rule at all.) A closure type and a local class have no unit of their own: their side is their owner's. **A friend-first entity is tied to its class the same way** (§7 U4, WP-175 fix round 4): an entity whose first declaration in an observer is an unqualified friend declaration in class `C` stays iff `C` stays, both ways. | primaries fact |

Consequences that need no rule of their own, because S1 is the trusted
base's definition:

- `template <> struct DenseMapInfo<Mine>`, `format_provider<Mine>`,
  `GraphTraits<Mine *>`, `yaml::MappingTraits<Mine>`,
  `cl::parser<Mine>`: specialisations of a dependency's template. They
  stay where the primary template lives. No list is needed.
- An owned definition of a function the dependency declares; an owned
  out-of-line member of a dependency's class.
- A declaration made by expanding a dependency's macro
  (`DEFINE_SIMPLE_CONVERSION_FUNCTIONS(Mine, MineRef)`): its name
  tokens are spelled in a read-only body.
- A forward declaration, in an owned header, of a dependency's class.

The **`kept` list** the run declares (§12.1) is the stay set minus the
entities that are dependency entities in *every* observer that declares
them: S2 to S7, and the S1 entities that some observer sees only
through owned declarations.

Members stay with their unit. A stayer nested in a namespace that
otherwise moves (`legacy::detail::X`) stays in `legacy::detail`: views
are per namespace, at every depth.

**A refusal of the stay set itself:** a class that moves with a base
class, member type or friend that S4 or S6 holds back is not a
problem (the uses are requalified). A stayer **inside a mover** cannot
exist (the unit is the namespace-scope declaration). A pin of a member
pins its unit.

## 5. Moving declarations

### 5.1 The rules

`B` is an owned opening of a namespace under the rule root: one row of
Kiln's `spec/ast.md` §19.4, with the name token, the braces and the
header's parts as file ranges.

| | Rule | Claim | Refused when |
|---|---|---|---|
| M1 | **No stayer in `B` in any observer** (the fold of the members fact): the root's name token is renamed. For `namespace legacy {` and for `namespace legacy::a::b {` that is the token `legacy`. An opening of a nested namespace written inside a renamed block (`namespace a {` inside `namespace legacy {`) needs no edit. | `replace` of the name token by `identifier("acme")` | the token is not tier 0 or agreed tier 2 (§9): `macro_body` or `crossing`, pin set = every mover in `B` |
| M2 | **Every unit in `B` is a stayer in every observer** (parsed members only; a skipped group no observer parsed goes with the block, D-skip, WP-252): nothing. | none | never |
| M3 | **Mixed:** M1's rename, and each **run** of stayers is wrapped. A run is a maximal sequence of stayers with nothing but white space and comments between them *in the file's bytes* (so every observer that sees one sees all of it); a directive, an `#include` included, ends a run. The wrap closes **every opening** from the member's innermost one up to the root's, one `}` per opening as written (`namespace legacy::a::b {` is one opening and one brace; `namespace legacy { namespace a {` is two), and reopens each by a copy of its header with the root's token replaced; then the reverse after the run. | two `insert` claims, one group, `indivisible` | below |
| M4 | **No empty root block.** Applies only to a run whose innermost opening **is the root's opening** (a member directly in `namespace legacy {` or in a nested-form opening). First thing after the opening brace: the opening keeps its name and only the trailing half is inserted (`} namespace acme {`). Last thing before the closing brace: only the leading half. "First" and "last" are read **on the file's bytes**, as runs are: nothing but white space and comments between the brace and the run. A directive between them (a skipped group's `#if … #endif` included) means that side is not first or last, and gets its half as M3 writes it (coordinator's ruling, WP-177). An opening that is one run: M2. M4 applies only to an opening **written by its file**: no token of its header, name or braces comes from a macro (WP-194 fix round 1, ruling 1). An opening some token of which an owned macro writes (`INL namespace legacy {` with an owned `#define INL inline`, `p04c`) gets the full wrap; one some token of which a macro outside the owned files writes is refused (`macro_body`, §9.3 row 2). One predicate (`OpeningWriter`, which follows every macro token's whole expansion chain) answers "who writes this opening" for the members fact, the kind-40 fact, the block claims and the wraps, so two sites cannot decide M4 differently. For a run deeper than the root's opening the full wrap is always written; it can leave an empty inner block (`namespace acme { namespace a { } }`), which declares nothing (`spec/verify.md` §2.1: an empty opening is no view). | one `insert` | as M3 |
| M5 | **An out-of-line definition or redeclaration at another scope** (`void legacy::C::f() {}` at global scope; `struct legacy::C::Inner {};`): the qualifier of the declarator is a written reference and is respelled by R3. Nothing is wrapped. | by R3 | by R3 |
| M6 | **A using-directive, a using-declaration, a using-enum-declaration or a namespace alias that is itself a member of `B`** moves with the block as bytes, and its *target* is treated by U1–U3. It is never a stayer by itself. A using-enum-declaration `using enum E;` is treated as a using-declaration of each enumerator of `E` ([enum.udecl]; WP-175 fix round 11, SF-J4): U2 and R2 apply to it and to the names found through it. | by U1–U3 | by U1–U3 |
| M7 | **A unit written only outside every opening under the rule root** (`template <> struct legacy::P<int> { … };`, `template <> void legacy::fs<int>(int);` at global scope; WP-175 fix round 4): the members fact gives it the status `outside_opening`. Its side is its entity's (S1 to S7, with or without a `stay`); nothing is wrapped; the qualifier of its declarator is a written reference and is respelled by R7 (R3), as M5's. | by R7 | by R7 |

The wrap for a stayer `M` in `namespace legacy { namespace a { … M … } }`:

```cpp
namespace acme { namespace a {
…
} } namespace legacy { namespace a {      // inserted before M
M
} } namespace acme { namespace a {        // inserted after M
…
} }
```

The reopened headers are built from the block's own header: each
level's bytes are a `copy` of that opening's header ranges with the
root's name token given as an identifier piece, so `inline`, attributes
(`LLVM_LIBRARY_VISIBILITY`, `[[gnu::visibility("…")]]`) and the nested
form (`namespace legacy::a {`) are repeated as written. The digest's
`enclosing` row carries linkage and visibility, so a header that lost
its attribute would be a finding.

What a wrap may write as a header (WP-194 fix round 1, rulings 4 and 5):
**only the source's bytes**. A header is copied when its `{` is a byte of
the file and its name is a file token, or the invocation of an object-like
macro whose replacement list is exactly the name (`#define NSNAME legacy`,
`namespace NSNAME {`): the invocation is what is replaced. A header an
owned macro writes whole (`#define BEGIN_NS namespace legacy {`) is
respelled from the macro's tokens only when they are exactly
`[inline] namespace name {` or its nested form, `inline` kept; any other
token (an attribute, a nested macro, an argument) refuses `macro_body`
rather than synthesise a header that drops it. A header whose range
`[opening, {)` holds a directive or a `_Pragma` is refused `directive`: a
copy would repeat it.

A copy repeats bytes, so a copied header that **expands a macro** must
mean the same at the copy point as at the opening (WP-194 fix round 2,
ruling 7, class D): the expansion is allowed only if the definition it
used is still the active one where the copy is written. This is read from
Kiln's preprocessing record, never by reading the bytes again: the
expansions whose name lies in `[opening, {)` of that inclusion, and every
`#define`, `#undef` and `pop_macro` of the same name between the `{` and
the copy point (in that inclusion, or in a file it includes there). A
builtin's expansion (`__LINE__`, `_Pragma` written by a macro) never means
the same twice. Any of these, or a record that is missing or incomplete
where the header expands something, refuses `directive`. An unchanged
macro (`namespace NS_ATTR legacy {` with `NS_ATTR` defined once) is still
copied.

From fix round 2, an owned object-like macro that names the root
(`#define NSNAME legacy`) and that some unit expands elsewhere than as the
name of an opening (`NSNAME::f()`, `#NSNAME` through a stringising macro)
is never renamed by its definition: every renaming expansion refuses
`macro_body` (ruling 2; kind 40's `foreign` flag).

### 5.2 Why observers agree

- The stay set is the basis's, the same in every observer.
- A run is defined on the file's bytes, not on what a unit parsed.
- Whether a block is M1, M2 or M3 is the block fact, a fold: an
  observer that sees only movers in a block that another configuration
  sees a stayer in still renames the header, and the other observer
  writes the wrap. An observer that sees *only stayers* in a block the
  fold calls mixed writes the M3 claims for what it sees.
- The runs are the fold's, over every observer, also for a block an
  owned macro opens that is wrapped whole (§9.3 row 1): never the
  direct members one unit parsed (WP-194 fix round 1, ruling 2).
- **D-skip** (195r §2.2, design 195-Ka §2.3, WP-252): dispositions are
  computed from parsed members only. 0 stayers: M1; stayers and 0
  movers: M2, skipped group or not; both: M3. An unread skipped group
  goes where the bytes around it go and is reported as uncovered with
  the block's disposition. Nothing in an M2 block changes, so no
  observer can be broken; the usual shape is `#if A` / a definition /
  `#else` / the other definition of the same entity, which must stay
  together. (Until WP-252 M2 had a second condition, "no uncovered
  range at member level", and a block with an unread group was treated
  as mixed: renamed, its visible stayers with it, `ABIBreak.cpp:12`.)
- Keep-whole, runs and mixedness are the basis's, never one unit's
  (WP-194 fix round 2, class B). A root with no mover anywhere is kept
  whole by the fold; a unit never decides to keep a root whole from
  what it parsed.
- Which opening writes `inline` is decided once (class A), by
  `slip_kiln::openings::written_inline` (WP-193 K1, WP-194 FR5) and
  `OpeningWriter`: whether a wrap copies or respells the header, whether a
  macro owns it, and where it lands all read that one predicate.

### 5.3 Refusals of a wrap

| Reason | When | Pin set |
|---|---|---|
| `macro_body` | the block's braces or header, or the member's first or last token, come from a macro body (`_LIBCPP_BEGIN_NAMESPACE_STD`), and the definition-level edit of §9.2 does not apply. Not a block of movers whose macro-written tokens are all spelled in owned files (an owned `#define BEGIN_NS namespace legacy {`, §9.3 row 1): it is renamed through the macro body's vote (WP-175 fix round 9, from WP-193's review p05); a mixed block of an owned macro is wrapped (§9.3 row 1) when its header is exactly `[inline] namespace name {` and refused otherwise. From WP-194 fix round 1: a **mixed** root some token of whose opening (name, first token, braces) a macro writes whose expansion chain reaches a file that is not owned (`INL namespace legacy {` with a read-only `#define INL inline`; ruling 1); and an owned macro writing a header that is not exactly `[inline] namespace name {` or its nested form (`#define BEGIN_NS namespace __attribute__((visibility("hidden"))) legacy {`; ruling 4), refused by the fold at every renaming expansion of that macro once one of them must wrap; the refusal's claim carries a note that quotes the header the macro writes (its detail). A root of movers only is renamed where its name is written, whoever writes its other tokens | the movers of the block (the block stays whole), or, for a member, see below |
| `directive` | (WP-194 fix round 1, ruling 5) the range `[opening, {)` of an opening a wrap closes and reopens holds a preprocessing directive: its copy would repeat it (`namespace legacy` / `#pragma push_macro("X")` / `{`). (Fix rounds 2 and 3, class D) a header written again at an insertion would not mean what it means where it is written: a builtin's expansion in it (`_Pragma`, `__LINE__`), or a `#define`, `#undef` or `pop_macro` between the header and the insertion naming an identifier the header spells, read from Kiln's records (`spec/migrate.md` §10.2) | the movers of the block |
| `crossing` | the member's extent is not a file range (it starts in one expansion and ends outside it) | the movers of the block |
| `mixed_expansion` | one macro invocation declares a stayer and a mover (`DEFINE_BOTH(Dep, Mine)`) | the movers it declares |
| `mixed_declaration` | one declaration with several declarators declares a stayer and a mover | the movers it declares |
| `conditional_split` | the two insertion points of a wrap are in different conditional groups, or (WP-194 fix round 2, ruling 3) a member whose first and last tokens are in different conditional groups (recorded as a `conditional_split` barrier, `spec/migrate.md` §2.2, so the fold sees it), or a `#if`, `#else` or `#endif` lies between a run's members and the brace M4 would rely on (under M4's byte reading that brace is never relied on across a directive; the clause is the guard that an implementation which decides M4 otherwise must refuse rather than write a half-wrap) | the movers of the block; with none, the root's subtree movers; with none there either, the root is kept whole (M2) and nothing is refused (see "A refusal pins something") |
| `inline_reopening` | the block reopens an inline namespace without the keyword, and the first opening of that namespace in some observer is in a read-only file: the movers' view would not be inline. Extended by WP-194 fix round 1 (ruling 6) and fix round 2 (rulings 5 and 6) with the **first-opening rule**: when the openings of a moved namespace disagree on `inline`, in each target (`acme`, `legacy`) the first opening in the unit's order that lands there must write `inline`; landing is read from the basis (not owned or root not renamed: `legacy`; else its block's disposition, a mixed block landing in both). An empty opening counts. | the movers of the culprits: for `legacy`, the openings landing in `acme` before the first one landing in `legacy`; for `acme`, the plain openings landing there before its first inline one, unioned with the root's basis movers (kind 41). |
| `inline_mismatch` | the moved namespace is inline and the destination's namespace of that name is declared non-inline in some observer, or the reverse. Forward, the post-image is ill-formed ("cannot be reopened as inline"); in the reverse it is well-formed, clang only warns, but the inline namespace's members become reachable through the destination, which changes lookup (WP-177 review). **The root form** (WP-193 fix round 2, WB1): the renamed root opening itself, refused at the root opening by WP-193, the nested form being M4-M1b's. **The root reopened without `inline`** (fix round 3, SF-C1): the root is inline through some declaration of it, and the opening to be renamed is written `namespace legacy {`; refused `inline_mismatch` (`inline_unknown` under K1 until WP-3850). | the movers of that namespace (the root form: the movers of the block; with none in an observer, it votes `keep` at the opening's name token) |
| `nested_opening` | (WP-193 fix round 2 records it here) a `--to` of more than one component past `--from`'s parent would be written on an `inline` or attributed root opening: `inline namespace acme::v2 {` and `namespace [[deprecated]] acme::v2 {` are ill-formed | the movers of the block across every observer, which then stays whole: a refusal of the fold from fix round 3 (WC3), as `macro_body` is |
| `include_split` | an owned or rebuilt file included at member level declares a stayer and a mover there; or (WP-175 fix round 4) **one text read two ways**: a member that one inclusion or one observer reads as a stayer and another as a mover (a header included twice in one translation unit under different macros), or a block that does not stay whose observers or inclusions see it under two views (two namespace paths, or included and not), a view outside the rule root included (`namespace other { #include "x.h" }`); or (WP-175 fix round 5) **one text nested two ways**: a nested or inline opening that exists in one reading and not in another (`#ifdef V2` around `namespace v2 {`, or a macro written as `namespace v2 {` or as nothing, as `ABSL_NAMESPACE_BEGIN` is), or under another name, so that one member text is a direct member of different blocks in different readings and a wrap written for one reading lands inside an opening of the other; it is refused when such a member stays in some reading or the opening it lies in holds a stayer; or (WP-175 fix round 6) **an opening the facts do not record**: a namespace opened by one included file and closed by another (`open.h` = `namespace v2 {`, `close.h` = `}`), whose braces the fold never sees, so a wrap could land inside it (always refused, also with no stayer: deliberately conservative), or one opening whose close brace is placed by configuration so that its bounds differ by reading, when its root holds a stayer. A root written by headers (`begin.h` = `namespace legacy {`, `end.h` = `}`) has no opening in any file: an owned unit in it fails the extract closed (`unit_unknown`), and an owned mover that no members fact records fails the fold closed, the mirror of the stayer check (`spec/migrate.md` §4.3). From WP-175 fix round 7 the same holds for **every declaration whose text spans inclusions**, not namespaces only: a linkage specification (`lopen.h` = `extern "C++" {`), a class or an explicit or partial specialisation whose body is opened in one file and closed in another or in a `.inc` (MF-G1); and **every opening of an owned file not under the rule root is a view**, wherever its encloser is written (`#ifdef O namespace other { #endif` in the same file, a macro, a root present in one reading only; MF-G2). Every declaration under the root in an owned file is a member at its own span, a member at a home span behind a barrier, `outside`, or no unit of its own; otherwise the extract fails closed (`unit_unknown`, the completeness check of `spec/migrate.md` §2.2, kind 3). From WP-175 fix round 8, an entity declared by a **block-scope** `extern` variable or function declaration is its own unit, recorded at the spans of the unit whose text writes the declaration and tied to it (§8), so a header's block declaration and a member of another view are never split; an anonymous union's members are units of the union; and an opening included inside a linkage block in the root is read as included in the root, one view with a direct inclusion. From WP-175 fix round 9, a closure owned by a template parameter or a function parameter writes its block declarations in the text of the template or function it parameterises (MF-I1); a class first declared by an elaborated-type-specifier inside another declaration (`struct C { struct F *p; };`, a parameter, a template argument, a base, a friend, an alias, an initialiser) is recorded at that declaration's spans and tied to it (MF-I2); a tie the extract knows of and cannot record, and two member spans that overlap without being equal, fail the extract closed (`unit_unknown`) | the movers it declares; for two views, the movers of every view; for one text nested two ways or an opening the facts do not record, the movers of the root opening's subtree (no block of it is wrapped) |
| `linkage_block` | the stayer is inside a `extern "C" { … }` block that also holds movers, inside the namespace. Recorded (WP-175 fix round 7, SF-G1) by giving every unit of a linkage specification or `export` block inside the root (braced or not, namespaces inside it included) the block's span as one member: a stayer and a mover at one span refuse as `include_split` (one text, `spec/migrate.md` §4.4), so the wire has no `linkage_block` code | the movers in the linkage block |
| `unkeyed_unit` | (WP-175 fix round 10) the block, or an opening nested in it, holds a unit under the root with no unit key (the digest gives it no key: `indeterminate`, such as a template whose requires-clause holds a lambda, or a TU-local unit declared in no file): no requalification can follow its uses, so its text must keep the old name, and a wrap reopens the old name only around stayers. Recorded by an `unkeyed` entry beside the `unrecognised` barrier at every span the extract records units at (`spec/migrate.md` §2.2, kind 3); content-keyed text (`static_assert`, a using-directive) keeps its barrier only and moves with the block. Its uses keep their meaning **by tie, never by respelling** (WP-175 fix round 11; `spec/migrate.md` §2.2 "Ties to a unit with no key"): a qualified use whose qualifier finds the same namespace from anywhere needs no edit; every unit holding an unqualified, argument-dependent or relatively qualified use of it (with the associated classes and enumerations of Kiln's set that bring the namespace ADL found it in, WP-217, and the using-declaration or directive lookup took), the keyed primary of a keyless specialisation, and the namespace-scope functions a class template's friend names are tied to it and stay with it; a use no unit can be tied to fails the extract closed. Refused at the root opening, `AllMovers` or mixed; with no mover there the root is kept whole (M2). The plan names the block and the unit, with the cause, and counts the blocks; the extract does not fail | the movers of the root opening's subtree (no block of it is wrapped) |

**A refusal pins something** (WP-175 fix round 5). A block-level refusal
whose pin set would be empty (the block holds no mover: it is mixed for a
skipped group or for its enclosing mixed block, or it is empty) is recorded
at the block's root opening with the root's movers instead; when the root
holds no mover either, nothing is refused and the root is kept whole (M2),
skipped groups or not: nothing in its text changes, so a disagreement of
views or of nesting cannot break it. Without this the round never converges
(a header included both at file scope and inside `namespace other` that is
empty in one inclusion; both readings of a nested split pinned).
A basis whose block refusal pins nothing is broken, and the map fails on
it rather than write no claim (WP-193 fix round 2, SF-B3).

**No refusal is dropped** (WP-193 fix round 2, SF-B2). A refusal of the
basis keeps a text where it is; a map that renames around it moves that
text, a user's `stay` among it. Until M4-M1b writes wraps, M4-M1a plans
the refusals of a root opening and those at a nested opening's own site
(its views disagree), and **fails the run closed** on any other it would
drop, with `unplanned_refusal`, the site and the refusal's own reason: a
member-level refusal inside a root it renames (an `#include` at member
level declaring a stayer and a mover; a member's `macro_body`), the same
inside a nested opening of such a root, and a refusal on a block that
needs no rename. M4-M1b consumes them (`docs/wp/WP-194.md`).

From WP-194 fix round 1 (ruling 3) this holds for **every** refusal of a
wrap, in map as in the fold: a wrap refused in a root with no mover to pin
(a root mixed only for a skipped group, with a stayer crossing a macro
boundary; the `move-conditional-split-refused` case once its pins stay)
keeps the root whole, in that observer's wraps and in its block claims,
instead of writing `pin none`. A root an owned macro opens pins, when its
own expansion holds no mover, the movers of the expansions that make the
macro rename (kind 40's `RenamingMacro.movers`, over every observer): once
they stay, no expansion renames the macro, and no wrap is needed. The claim
writer checks it: a refusal with an empty pin set is an error unless its
reason cannot be cured by pins (`nested_opening`). A cure may take more than
one round when a refusal inside a nested opening pins that opening's movers
first and the root's next (`a5`, `d7` of the round's tests), but every
round pins something and the loop ends.

From WP-194 fix round 2 (ruling 3) a unit never keeps a root whole on its
own: a refusal in a mixed root none of whose movers the unit parsed pins
the movers the basis records for that root (per-file extension kind 41),
and keep-whole is the fold's (§5.2). From fix round 4 (MF-D1) the claim
that no pin cures a refusal is global, so it is decided from the basis,
never from one observer's parse: "this observer parsed no mover" is not "no
pin cures", and a per-observer `pin none` would absorb every other
observer's pins in the join. Kind 41 lists every renamed root's movers, and
an inline refusal of an opening with no mover in the unit pins them. The
one remaining `pin none` (besides `nested_opening`) is an inline refusal in
a root that declares no entity in any observer (renamed whole, with no
mover to pin): its claim note names the user action (write `inline` on the
opening, or remove it).

A member that is **a whole macro invocation** (the declaration's first
and last tokens are the invocation's first and last file tokens) is
wrapped as a unit around the invocation: tier 1 is not needed, the
insertions are at tier 0 on either side. This is the common LLVM case
(`DEFINE_SIMPLE_CONVERSION_FUNCTIONS(Mine, MineRef)` inside a block).
(`LLVM_YAML_IS_SEQUENCE_VECTOR(Mine)`, by contrast, is invoked at
global scope and its read-only body opens `namespace llvm` itself:
nothing to wrap, everything it declares is S1.)

**`#include` at member level of a block.** The directive ends runs, as
any directive does. What the included file declares there:

- a **read-only** file (`namespace legacy {` / `#include <dep/list.def>`
  / `}`): its declarations are dependency entities (S1) and stay. The
  `#include` line is wrapped as a unit, at tier 0 in the owned file,
  exactly like a run of one stayer. Its trailing half is bound at the
  next line's start (§5.4).
- an **owned or rebuilt** file whose declarations there all move in
  every observer: nothing; they move with the block around the
  directive.
- an owned or rebuilt file that declares, there, a stayer and a mover:
  `refuse(include_split)`, pin set = the movers it declares. (A wrap
  inside the included file would close a block opened in another
  file.) If everything it declares there stays, the directive is
  wrapped as for a read-only file.

A member that **contains** directives (`#ifndef NDEBUG` inside a class)
is no refusal: the wrap inserts before and after the member and copies
nothing of it.

### 5.4 Insertion claims (the format change)

`spec/edits.md` §4.2 has `replace` with `lo < hi`; §11 lists insertion
as left out. M4 adds:

```
insert := at:    Place       lo = hi, a file offset at tier 0
          side:  before | after      which neighbour token the text binds to
          rank:  u32                 order among insertions at one offset and side
          pieces: list<Piece>        literal, identifier and copy pieces; no spelled piece without a key
```

- The site key of an insertion is `(file, at, side, rank)`. Unanimity,
  `divergent`, `contested` and `site_refused` are as for `replace`.
- `side` decides what happens when the neighbour is replaced or copied:
  an insertion `before` token `t` travels with `t` when `t`'s range is
  carried by a `copy` of another edit, and an insertion `after` `t`
  likewise. An insertion strictly inside a range another edit
  *replaces* is `contested`.
- An insertion whose offset has a preprocessing directive between it
  and the token it binds to is refused in map (`directive`).
- A trailing half after a directive (the `#include` line wrapped as a
  unit, §5.3) is an `after` insertion bound to the directive's last
  token (the `>` or the closing `"`), with its offset at the **next
  line's start**, just after the line ending (`\n` or `\r\n`). At the
  line's end the run would be written inside the directive, and apply
  refuses the set (`spec/edits.md` §4.2, §7.1 *Context*).
- Ranks used by M4: 0 for a wrap's closing half at an offset, 1 for a
  reopening half, 2 for a paired directive. Two halves at one offset
  share it only across a directive (WP-194 fix round 1, correcting "never
  share an offset"): the trailing half after an `#include` wrapped as a
  unit is at the next line's start, and when the next run starts on that
  line its leading half is at the same offset (`p08`, `p08b`). They then
  differ in side (the first `after`, the second `before`), so rank never
  orders them and cannot change the output.
- Apply writes insertions at an offset in `(side, rank)` order, `after`
  before `before`: at a shared offset the closing half of the run before
  is written first, then the opening half of the run after
  (`#include <ro.def>` / `} namespace acme {` / `} namespace legacy {`). White space: each insertion is written on a line of
  its own, with the indentation of the line of the token it binds to;
  apply adds the line breaks. 08's re-indentation package may refine
  this; the tokens are what is specified.
- The verifier needs nothing new for an insertion as such: the
  post-image is parsed and every entity is compared under the declared
  rules. An insertion has no spelled obligation unless a piece carries
  one.

This is package M4-F1, owned here; 08's `insert` (its E2b) and
`reopen` (its E8) lower to it. The part that carries a `spelled`
piece into the verifier's obligations (a paired directive's namespace)
is **trusted base** and is reviewed as such.

### 5.5 Proof obligations of a move

| Edit | What proves it |
|---|---|
| a renamed block name | no obligation at the token (a declaration name has none: review 1, MF5). The declared rule: every owned entity whose path passes through the block has, post-image, the key the rule gives it, and every unit's digest is equal under the rule. A block renamed that should not have been leaves a `kept` entity under the new name: finding. |
| a wrap | the wrapped entity's key is unchanged and it is in `kept` or is a dependency entity; an entity wrapped that should have moved is `stale` (`spec/verify.md` §9.2). The entities around it are compared as any others. |
| a block left alone (M2) | every entity in it is unchanged; if one should have moved it is `stale`. |

## 6. Requalification: the one rule set

This section is normative for both the native transform and the L2
`relocate_namespace` of 08. The rules say what is written at a written
reference after the run. They are **sufficient conditions computed
from Kiln's lookup record and the basis**: no rule runs lookup in an
imagined program. Where a rule cannot be sure, it qualifies; where it
cannot qualify, it refuses. The proof is never the rule: every entity
holding an edited name must have its pre-image digest under the
declared rules, and each edited name carries a spelled obligation
(`spec/verify.md` §10).

### 6.1 Inputs

For a written reference `W` at place `p` in owned file `F`:

- `E`, its referent, or its found set if it is dependent (Kiln
  `spec/ast.md` §18.2, §18.12); for a name found through a
  using-declaration, the shadow it was found as and the declaration
  behind it (`Ast::using_shadows`, `using_named`: at the pin);
- **the scope `E` was found in**: a namespace, or a *local scope*
  (a block, a function's parameters, a class with its bases, a
  template's parameters, a lambda, an enumeration);
- its role (§18.3 and §18.13: `Operator` and `UdSuffix` included) and
  `how` (§18.7): `Unqualified`, `Qualified`, `Member`, `Adl`, `Both`,
  `Builtin`, `Injected`, and the using-directive it was found through,
  if any;
- for `Adl` and `Both`, the associated set: namespaces, classes and
  enumerations; for an operator expression, the same set **computed by
  Slip from the canonical operand types** (R6b);
- `ctx(p)` and whether it moves; `home(E)`;
- `capture(F)` from the basis;
- the tier of `W`'s tokens (§9).

A use **needs an edit** when the rules below give bytes different from
those written.

### 6.2 The rules

| | Rule |
|---|---|
| R1 | **Read-only files are never edited.** A reference in one whose referent stays is skipped. A reference in one whose referent is a mover is `refuse(not_owned)` with pin set `{E}`: the dependency names something the run wanted to move. (For a per-inclusion read-only reading of an owned file the same holds.) "A dependency's code does not see what moves" is **false for its templates**: a dependency's template instantiated with an owned type looks up `hash_value(x)`, `begin(r)`, `operator<<` by ADL at instantiation. Those are per-specialisation rows (Kiln §18.9) and are examined by the clauses that read the associated set: R6a (i) and (iii), R6b (i) and (ii). R6a (ii) cannot fire there: the context does not move and has no new chain (WP-178 ruling 1 corrects revision 1's "R6a (ii)"). Where one of them would qualify or refuse, the row cannot be edited and is `refuse(not_owned)`, reported at the token in the read-only file, with **the ADL pin set of §11.3** and not "the callee": for a split, the callee if it moves and the associated entity that must stay beside it (a dependency's `legacy::hook`, found by ADL alone for a moving `legacy::Mine`: `{Mine}`; the callee stays already and pinning it changes nothing); for a greedy arrival, the associated entities that move. S4 (b) is the use-driven half of this: it keeps an owned callee beside the arguments that stay, so that no refusal arises. A callee that ordinary lookup also finds from the template's definition (`Both`) is not split. |
| R2 | **Keep `W` when it provably still denotes `E`.** **(0) Local scopes first** (review 1, MF1): a name found in a local scope (a block, parameters, a class or one of its bases, template parameters, a lambda, an enumeration) is kept with **no capture test and no side test**: lookup finds it before any namespace is searched, before and after the run. (Without this a local variable `size` is "captured", and an inherited member call `f()` is respelled `legacy::Base::f()`, which turns virtual dispatch off.) In the other cases the **first identifier of `W` must not be in `capture(F)`** (review 2, MF4). (a) `W` is qualified and every namespace component of its qualifier names, post-image, the namespace on `home(E)`'s path that it named before. (b) `W` is unqualified, `how` is `Unqualified` with no directive, and the namespace it was found in is, post-image, still on `ctx(p)`'s chain: `E` and `ctx(p)` are both movers, both stayers, or `E` is not under the rule root at all. (c) `W`, or the first component of its qualifier, was found through a using-directive `U`: `E` is, post-image, a member of a namespace that `U` or the directive U1 writes nominates from a scope that still applies. (d) `how` is `Member`, `Injected` or `Builtin` (for operators see R6b). **(a) and (b) do not keep a name found in a namespace through a using-declaration or a using-enum-declaration there** (`found` is its shadow; WP-175 fix round 11, SF-J4): the qualifier, or the scope walk, names the namespace the declaration is in, not `home(E)`'s, and U2 decides it. So `legacy::b`, found through `using enum E;` in `legacy`, is not kept once the using-enum moves, even though `legacy` still names `home(E)`'s namespace: it is requalified in full (`legacy::E::b`, or `acme::E::b` when `E` moves). |
| R3 | **A qualified name is respelled by its referent, not by its components.** If R2 fails, the qualifier becomes `home(E)`'s path: with as many leading components dropped as `W` had dropped **only where the first identifier that remains is not in `capture(F)` and names, post-image, the namespace it named** (MF9); in full from the root otherwise, under R10. A leading `::` is kept if written. This has an answer when a namespace has two views: `legacy::x::T` is `acme::x::T` iff `T` moves. A component that is a namespace alias is kept iff U3 says the alias, post-image, denotes the namespace on `home(E)`'s path; otherwise it is replaced by the path. A name whose scope is the global namespace or a class in it (`Y::X` captured) becomes `::Y::X`. |
| R4 | **Qualify what the move parted, and what is captured.** An unqualified `W` found by ordinary lookup in a namespace, where R2 fails, is written as `home(E)`'s path from the root followed by the name: `legacy::StringRef` from moved code, `acme::Mine` from code that stays, `::log` for a global captured by the destination. Always from the root, never a relative form. **The path names the named, non-inline namespaces only**: an unnamed namespace on `E`'s path is left out (its members are visible through its parent), and an inline namespace is written only where `W` wrote it. R10 applies to the root component. |
| R5 | **Capture.** `capture(F)` is the union, over **the observers that read `F`**, of five sources. (c1) *The new chain:* identifiers declared pre-image in the closure of any namespace that the rule gives some moving context in `F` as a new enclosing namespace: the destination **and every nested namespace a moved one merges with** (`acme::sub` for a context in `legacy::sub`: MF5), with inline children walked (MF12, `inline namespace __1`) and directives followed. (c2) *Kinds:* each (c1) entry records what the identifier is declared as there (namespace, function, greedy function template, anything else); R6a (ii) and (iii) and `opcapture` read the kind, for the new chain and for the post-image namespaces of moving associated entities. (c3) *Arrivals:* R11. (c4) *After a new directive:* U1. (c5) *Shadowed roots:* R10. **One exemption:** a declaration of `i` *as a namespace* `acme…::i` does not capture a component that named the namespace `legacy…::i` (the rule merges the two; without this every `detail::x` on both sides is qualified); the set records it as `merge-only`. Operator names are never in the set (R6b). The set is of identifiers, not entities: it over-qualifies and never under-qualifies. |
| R6a | **ADL, named functions** (`how` is `Adl` or `Both`). Kept iff all of: (i) post-image, `home(E)` **is the namespace of** at least one associated class or enumeration of the call (Kiln's recorded set; inline namespaces count with their parent), or `E` is found from `ctx(p)`'s chain in the `Both` case under R2(b); (ii) **ADL is not turned off:** the name is not declared **as a non-function** in the closure of `ctx(p)`'s new chain (c1; MF6: a dependency's object `acme::f`); (iii) **no greedy arrival:** the name is not in `opcapture(F)` (R6b: a function template with a bare template parameter, in the new chain's closure or in a moving associated entity's post-image namespace). If (i) or (ii) fails the call is qualified by R4, which fixes the lookup to `home(E)`. If (iii) fails it is qualified by R4 when the greedy template is not in `home(E)`'s closure, and `refuse(adl_captured)`, pin set `{E}`, when it is (qualifying into a populated namespace still offers the template: review 1, `s01`). A **hidden friend** (no declaration at namespace scope; Kiln's redeclaration chain) has no qualified name: where a rule would qualify it, `refuse(adl_only)`, **pin set `{ctx(p)}`** (WP-178 ruling 2). Only (ii) can ask for it: (i) cannot fail for a hidden friend, because the class that declares it is an associated class of every call that finds it ([basic.lookup.argdep]/4) and is its unit, so `home(E)` is that class's namespace whatever moves. With the context kept out of the destination no non-function is on its chain; the friend and its class move as they would have. (A non-function of the friend's name in the class's **own** post-image namespace is not this case: the class collides, S5.) A hidden friend that only fails (iii) is **kept** and proved by digest equality (it beats a generic template by being more specialised: `s02`). Other candidates that arrive in an associated namespace are not predicted: digest equality (R6b (iii)). |
| R6b | **Operators and literal operators.** Input: Kiln's rows of role `Operator` and `UdSuffix` (§18.13: user-declared callees, `how` as `Member`, `Adl` or `Unqualified`) **and Slip's own walk of the tree for every operator expression with an operand of class or enumeration type**, because the pin has **no row for a built-in selection** (review 1, MF8) and no `Both` or associated set for operators (Kiln's WP-2920). For each such expression Slip computes the **full associated set from the canonical operand types** by the language's rule (the type, its bases and enclosing class, its template arguments, through pointers, references and arrays); The walk tests the expressions that are **not type-dependent**: those of code that is not a template, those of every recorded instantiation, and the non-dependent ones of a pattern. A type-dependent expression of a pattern has no selection and gets no test of its own (the end of this rule). For a tested expression the set is **unknown** when an operand's canonical type is on the closed list U1 to U7 below the table; unknown is never empty, the interim is **fail-closed**, and what is then kept and what is `refuse(operator_unknown)` is said there too (WP-178 ruling 3). They cannot be requalified, so the rule is *keep or refuse*. (i) **Lost:** a non-member callee `E` is kept iff, post-image, `home(E)` is the namespace of an associated entity (S4's test, not "same side": `s10`), or `E` was found by ordinary lookup in a namespace that is still on `ctx(p)`'s chain **and no namespace nearer on the new chain declares that operator's name** (unqualified lookup stops at the first namespace that declares the name: an unrelated `acme::operator==` hides a global one, `s12`); else `refuse(operator_split)`, with the pin set of §11.3 for the route the row records: the ordinary-lookup pin set for `Unqualified`, the ADL pin set for `Adl` (WP-178 ruling 6: revision 1's "`{E}` if the operand types stay" named a unit that may stay already, as the global `operator==` of `s12` (b) does, where the set is the context alone). (ii) **Greedy capture, whatever the callee, built-in included** (review 2, MF7): if the context moves or an associated entity moves, and the operator's name is in `opcapture(F)`, `refuse(operator_captured)`, pin set = the context and those units. `opcapture(F)` holds a function or operator name iff, in some observer of `F`, the closure of a new-chain namespace or of a moving associated entity's post-image namespace declares it as a **function template one of whose parameters is a bare template parameter** (`E`, `const T &`, `T &&`). (iii) **Everything else is kept and proved by digest equality.** The identifier test of R5 is *not* applied to operators: any real destination declares `==` and `<<`. A non-template operator there can win only through a conversion, and deciding that is overload resolution; the holder's digest names the function chosen (or that it was built-in), so a change is a finding at the expression and an ambiguity is a post-image error there. For a type-dependent operator in a **template pattern** the same holds **per recorded instantiation**: the instantiated expression has canonical operand types and is tested as any other, and a refusal is reported at the pattern's token. The pattern's own found set is G-pat's (§12.3). **A pattern no observer instantiates is not refused**: nothing was selected there, so the plan has nothing to keep or lose, and if its found set differs post-image the verifier lists the site `unwitnessed` (residue; `notes/m4-trusted-base-gaps.md` §3.3). `operator_unknown` is never the answer to "dependent" (WP-178 ruling 3). |
| R6c | **Lookups with no token**: `begin`/`end` of a range-based `for`, `get` and `tuple_size` of a structured binding, the conversion function of an implicit conversion, `operator new`/`delete` chosen for a class, the customisation points of a coroutine, a defaulted comparison's calls. Kiln has no record (§16, KM2). The tree shows the construct and, for most, the function chosen. **Kept** when the chosen function is a member or builtin, or when post-image its home is the namespace of an associated entity of the operand types (R6b's computed set and test (i); `begin`/`end` and `get` are found by ADL only, but `operator co_await` and a defaulted comparison's operators are also found by ordinary unqualified lookup, and a class's `operator new`/`delete` by class then global lookup, so the test is conservative there: it can refuse a construct whose post-image lookup finds the same function, with arrivals still checked by R6b (ii) and (iii); WP-178 re-check N-2); **`refuse(implicit_split)`** at the construct otherwise, pin set as R6b. When the tree does not show the chosen function, the test is made as if a non-member in the operand type's pre-image namespace were chosen. Arrivals are R6b (ii) and (iii). S4's hook list keeps `begin`, `end` and `get` with operands that stay (review 2's `rangefor_begin`). |
| R7 | **Declarator qualifiers, elaborated specifiers, base specifiers, `friend` declarations, designators**: roles `Redecl`, `Elaborated`, `SpecTarget`, `Designator` are written references; R2–R5 apply. A friend declaration is U4. |
| R8 | **Tiers** (§9). A reference at tier 0, tier 1, or tier 2 with unanimous expansions (§9.2) is edited. One at tier 2 without unanimity, tier 3 or tier X that needs an edit is `refuse(macro_body)` (or the tier's reason), reported per macro. One that needs no edit under R2 is silent. |
| R9 | **Dependent names** (no single referent). **A dependent name that needs no edit is kept, whatever its found set**: R9 decides only names that the other rules would change (an ADL-only name in a requires-expression with an empty found set is left alone: `s08`). When the found set at the definition (§18.12) is not empty and R2(b) or R5 fails for it: if every member is on one side, R4 qualifies with that side's path; if the set is split, `refuse(dependent_split)`. A dependent call with an ADL row in a recorded instantiation (§18.9) whose callee is not in the definition's found set is `refuse(dependent_adl)` when a rule would qualify it: qualifying would lose that callee. The added qualifier is proved by G-dep. A dependent name that is **kept** in a moved template can still have a different found set post-image (the new chain declares the name): that is G-pat's case, not a refusal, except R6b (i)'s hiding test, which applies to dependent operators by the selections of the recorded instantiations. **Until V2 lands**, every dependent name that needs an edit is `refuse(dependent)`; that interim is on the critical path (it is part of M4-R1a). Pin sets (§11.3; WP-178 ruling 6, replacing revision 1's sentence, which could name a set that changed nothing): for `dependent_split`, **the movers of the found set**, whether or not the context moves: the set is then on one side and R4 qualifies it; for `dependent` (the interim) and `dependent_adl`, where no qualifier may be written, **the movers of the found set and `ctx(p)`'s unit if it moves**: the name then needs no edit under R2(b). |
| R10 | **The root that Slip writes is itself a first identifier.** `legacy` or `acme` at the head of a path written by R3 or R4 gets a leading `::` iff it is in `capture(F)`: by (c1), (c3) or (c4), or by (c5): some observer of `F` declares that identifier in a scope, other than the global namespace, that encloses a place in `F` (`namespace other { namespace acme { … } }`, a class member named `legacy`). The decision is per file, so every observer writes the same bytes. |
| R11 | **Arrivals.** An unqualified or first-identifier `W` in a context that does not move and whose chain already contains the destination (a resident, a dependency's code in `acme`, code after an existing `using namespace acme;`), found outside the destination, whose identifier is the identifier of a mover that some observer of `F` declares before it: the identifier is in `capture(F)` (c3) and R3 or R4 respells it to what it denoted. In a read-only file that is `refuse(not_owned)`, pin set = the movers of that identifier. Functions that arrive as **ADL candidates** for calls already associated with the destination are R6a (iii) in owned files; in read-only files, and for operators, they are not predicted (X5): the verifier reports a changed callee at the call, and the repair is a pin or `stay`. The survey lists the arriving function names that are ADL call names in the destination, as a watch list. |
| R12 | **Never a fragment of a name.** A claim covers the whole written name (qualifier and identifier, Kiln's `qual` and name extents) as one `spelled(K, text)` piece with `E`'s key. A name whose tokens are not all at one tier and in one place (the file, one argument, one definition's body) is `crossing` **where it needs an edit** and silent where it needs none. R12 is tested after R1 and before R8: such a name is not a tier 2 reference, casts no vote at a definition, and is not asked for unanimity (WP-178 ruling 5). So `#define QUAL(x) legacy::x` is `refuse(crossing)` at each expansion whose referent moves, whatever the other expansions name; an expansion of it in a read-only file with a moving referent is R1's `not_owned`. The site is the place in the file where the name's first token is written or expanded (the invocation `QUAL`); the pin set is `{E}`. Why not edit `legacy` in the body when every expansion's referent moves: that claim would cover a fragment, and it would be answered by a different entity in each expansion, where `spelled(K, text)` has one key; it is the respelling by component that R3 rejects. |

**R6b's interims, in full (WP-178 ruling 3).** They last until Kiln
gives the records (KM1, WP-3722); each is fail-closed.

*The unknown associated set.* The walk (M4-R3a, WP-176) gives a set or
"unknown". For a tested expression (never a type-dependent one) it is
unknown exactly when the canonical type of an operand, or a type the
language's rule reaches from it, is one of:

| | The type | Example |
|---|---|---|
| U1 | is or contains an error | an operand that did not parse |
| U2 | an **overload set**: the name or the address of an overloaded function or of a function template. The language gives it a set, the union over the members' parameter and return types ([basic.lookup.argdep]/3); the walk at WP-176 does not compute it | `out << manip` |
| U3 | a bound member function or a builtin function, as a placeholder type | `(x.f) == y` |
| U4 | a placeholder not deduced (`auto`, a class template name awaiting its arguments) outside a dependent expression | |
| U5 | a reflection or a splice (`std::meta::info`) in a unit that does not declare `std::meta` | |
| U6 | nested deeper than the walk's limit (64) | |
| U7 | a kind the walk does not list: one Kiln adds after the pin; sugar left after canonicalisation; a dependent kind in an expression that is not type-dependent (a defect of the record) | |

With an unknown set:

1. R6b (i) can hold only by its ordinary-lookup half (`E` found by
   ordinary lookup in a namespace still on the chain, and not hidden).
   A member or a built-in callee is not under (i).
2. R6b (ii) is tested against `opcapture_all(F)`: the operator names
   that some observer of `F` declares as a greedy template in **any**
   namespace under the destination root or in its closure, whether or
   not the context moves. An entity that is not known can move only
   into one of those.
3. An expression that passes both is kept and proved by digest
   equality, as (iii): the unknown set changes nothing that (iii) does
   not already leave to the digest.
4. One that fails is `refuse(operator_unknown)`. Its pin set is the
   ordinary-lookup pin set of §11.3 when the row is `Unqualified` and
   it failed (i) alone; otherwise it has **none** (`pin none`): the
   units that would have to stay are the ones not known. By hand:
   write the operator as a call (`legacy::operator<<(a, b)`, which R3
   then respells), or name one function where the overload set stood.

*The directive of an operator row (Kiln WP-3722, a confirmed defect of
the pin).* The using-directive an operator was found through can be
missing from its row when the expression is inside a class that
declares a member `operator@` of the same name (the class's definition
and its members' definitions, out-of-line ones, nested classes and
lambdas included), and nothing in the row says so. Until Slip's pin
has WP-3722, such a row with `how` `Unqualified`, no directive, and a
callee whose namespace is not on `p`'s chain has an **unknown
directive set**. (Lookup that finds a name in a namespace not
enclosing the place went through a directive or a using-declaration,
and a using-declaration has its shadow; a callee whose namespace *is*
on the chain is found by the chain itself, whatever a directive adds.)
Neither R2 (c) nor the ordinary-lookup half of R6b (i) is taken for
that row. It is kept only when (i) holds through an associated entity;
otherwise `refuse(operator_unknown)`, **pin set none**: `E` would have
to stay reachable through a directive that is not known, and U1
decided that directive without this use among the keys it reaches. By
hand: a using-declaration for the operator in the class's namespace,
or the operator written as a call.

### 6.3 What the rules write on LLVM, and why per use

With ADT and Support read-only, moved code says `llvm::StringRef`,
`llvm::cl::opt`, `llvm::isa<X>(v)`, `llvm::errs()`. That is many edits
(§13.4 budgets for 10⁷ live edits) and every one is exact, local and
proved. The alternatives put a directive or a using-declaration into
the shared destination (X2). In the operator's case the same choice
holds with more force: `acme` belongs to other teams.

One hazard specific to C++17 is covered by R4 and worth naming:
`isa<X>(v)` written unqualified in moved code would no longer find any
template named `isa`, and then `isa < X` does not even parse as a
template-id. The name has a referent pre-image, R2(b) fails, R4
qualifies; where the argument is dependent it is R9.

### 6.4 What qualification cannot change

For a non-dependent call, `home(E)::f` finds the declarations of `f`
in `E`'s post-image namespace visible at `p`. **When that namespace
holds, post-image, only what `E`'s namespace held before** (a stayer
qualified into `legacy`; a mover qualified into a destination that
declares no other `f`), the set is a subset of what was offered and
contains `E`, so `E` still wins. **When the destination is populated
that is false** (review 1, `s01`: `acme::process(v)` also offers the
dependency's `acme::process` template): qualification fixes *where*
lookup happens, not who wins there. That is why R6a (iii) refuses
instead of qualifying when the greedy template lives in `home(E)`,
and why S5 keeps same-signature movers out. For a dependent call
qualification also loses what ADL would find at instantiation (R9).
None of this is relied on for the proof: the digest of the calling
entity names the callee.

## 7. Directives, using-declarations, aliases, friends

| | Rule | Refused when |
|---|---|---|
| U1 | **An owned using-directive at `q` in `F` nominating a namespace `N` under the rule root.** *Reached*: the entities found through it in any observer, by unqualified lookup or by a qualified name whose scope holds the directive (`::x`, `M::x`). If none of them moves: **no edit**. If some move, a directive for the movers' view is wanted: `using namespace <rule(N)>;` **paired** after the old one (`insert`, rank 2, a `spelled` piece keyed by the namespace), or the old one **retargeted** (`replace`) when no reached entity stays and no observer of `F` declares a stayer's view of `N` before `q` (the old root might not be declared there any more). A keyless unit has no key and is in neither key list: the fact's `reached_unkeyed` counts as a reached entity that stays, and `before_unkeyed` as a stayer's view of `N` declared before `q`, so either one rules out the retarget; neither makes the movers' view declared before `q` (`spec/migrate.md` §4.4; WP-192 review, WA3). The new directive is written only if the directive fact folds to *safe*: in **every** observer of `F`, (i) the movers' view of `N` is declared before `q` post-image (decided from the fact's bounded sample of members declared before `q`: if every sampled member stays and there are more, the answer is "not declared", which only costs qualification), and (ii) **every identifier token after `q` in the translation unit (for a directive at block scope: after `q` in that block, which is its whole reach), qualified or not, in whatever file** (MF8: a directive is seen by later blocks of its namespace and by every qualified name into it), whose identifier is declared in the closure of `rule(N)`, is one of: a declaring name or a member name after `.` or `->`; a reference found in a scope nested inside the directive's scope; a reference whose referent is post-image a member of that closure; or **a reference in `F` itself that R3 or R4 can respell**. The last kind joins `capture(F)` (c4) and is respelled. A token test, never a lookup; a dependent name counts by its token. | Not a refusal of the run: when the fact is not *safe* (`unpaired`: a captured token in another file or a read-only one, at a tier that cannot be edited, or the destination not declared before `q`), **no directive is written and every reached mover's use is qualified by R4**, which is always right. An operator or literal operator reached only through the directive is then `operator_split`. Reported as a note per directive. |
| U2 | **An owned using-declaration `using legacy::x;`.** Kiln gives the full set it names (`using_named`) and its shadows. Respelled by R3 when everything it names moves; kept when everything stays; when it names functions on both sides, replaced by two using-declarations (one `replace` of the whole declaration: a `copy` of the original and a second with the other path). **Byte form:** the second follows the first on its own line, with the original's indentation (`using legacy::f;` then `using acme::f;`, as `using-decl-split` shows). **Capture:** a using-declaration that names `acme…::x` brings in *every* `x` declared there, so if the destination namespace declares `x` pre-image (other than as a merging namespace) the respelling or the split would add shadows (`s03`: 1 becomes 3). A using-declaration at class scope (`using Base::f;`) is R3 on its qualifier. A name found *through* a using-declaration is kept when the using-declaration and `ctx(p)` are on the same side, and is otherwise R4 to the underlying entity. **A qualified name found through one** (`N::x`, found in `N` through `using legacy::x;` there) is kept iff the using-declaration stays in the namespace its qualifier names, post-image, and is otherwise R4 to the underlying entity, in full. **A using-enum-declaration** `using enum E;` is a using-declaration of each enumerator of `E` (M6): a name found only through it follows it as above (`legacy::b` from `using enum E;` in `legacy`, once the using-enum moves, is `legacy::E::b` or `acme::E::b`, by `E`'s side; WP-175 fix round 11, SF-J4). | `using_captured`: the destination namespace already declares the name. Pin set = the movers the using-declaration names (they stay, and it is kept as written). |
| U3 | **An owned namespace alias `namespace L = legacy::x;` or, inside a block, `namespace D = detail;`.** The target is a written name with a decided referent, and R2, R3 and R10 apply to it **like any other name** (so an alias that moves as bytes inside a moved block and would now find `acme::detail` by its first identifier is respelled from the root: `s04`). The referent is decided by the fold from the aliases fact: reached entities all move → the movers' view (`acme::x`); all stay, or none reached and the namespace has a stayer's view in some observer of `F` → the stayers' view (`legacy::x`); **both → the stayers' view**, and each use through the alias whose referent moves is respelled in full by R3 (the alias component is replaced by the path). **What is decided together is one alias** (WP-192 re-check c, SF-c1): its rows of the aliases fact are joined only when they are re-declarations that one observer sees together, or the same declaration (file, offset) seen by different observers. A namespace alias has no linkage, so rows that only share a declaring scope and a name are different aliases: two file-scope `namespace GL = legacy::in;` in two `.cpp` files, one reaching a moving `P` and the other a staying `g`, are decided apart (movers' view, stayers' view); joined, both would get the stayers' view, and `a.cpp`'s `GL::P` would name nothing (`spec/migrate.md` §2.3, kind 24). **The view chosen must be declared before the alias in every observer that reports one of the alias's rows**; where it is not, U3 does not choose: `refuse(alias_view)` at the alias. **A keyless unit reached through the alias counts as a reached stayer** (WP-175 re-check l, WL1, and the review of its follow-ups, WF1): the aliases fact's `reached_unkeyed` flag is set by reach, whenever any unit reached through the alias has no key, crediting every alias on the chain (`namespace L2 = L;`: a use through `L2` reaches through `L` too) and covering every alias this rule decides, also one outside the rule root's namespaces (`spec/migrate.md` §4.4). It is not set by WJ2's WK2 tie, which only keeps the alias's unit with its user. A set flag reads as a reached stayer (the keyless unit's root is pinned, and nothing respells a keyless name), so the decision is "both" or "all stay", which gives the stayers' view, and R3 replaces the alias component for the keyed movers. Counted by keys alone, `namespace L = ::legacy::in;` reaching the keyless `rf` and a moving `P` would get the movers' view, and `L::rf(0)` would name nothing, or, with a dependency declaring `acme::in::rf`, call that function instead; the same holds for a file-scope `namespace GL = legacy::in;`, and for `L` when `namespace L2 = L;` and `L2::rf(0)` is the only use of `rf`. | `alias_view` when the chosen view is not declared before the alias in some observer that reports it (re-check c of WP-192); the mixed case is a note per alias. |
| U4 | **Friend declarations.** `friend class legacy::X;` and `friend void legacy::f(T);` are qualified names: R3. An unqualified friend declaration that names an entity declared earlier binds by one of two rules, which Kiln records (`friend_binding`): **the innermost enclosing namespace** (a function, a function template or `friend class X;` without a template-id: [dcl.meaning]) or **ordinary lookup** (a template-id, [temp.friend]/1.3, and a friend type written without a class-key). Under the innermost rule it is kept iff the class and the entity end on one side, and is otherwise respelled with a qualifier. Under ordinary lookup it is kept only when Kiln's answer for the declarator on the post-image is the image of the entity it named, and is otherwise respelled. Until Kiln gives both records nothing is kept: the declaration is respelled from the root by its referent (design 232r). A respelled template-id friend can still bind an arrival in the destination; that is S5's and R6b's class and is shown by digest equality on the found set. A friend declaration that is a definition cannot be qualified and ties its entity to the class as a first declaration does. **An entity whose first declaration in an observer is an unqualified friend declaration in class `C` is tied to `C`** (WP-175 fix round 4; a function, a function template, a class or a class template): it stays iff `C` stays, an S7 iff carried by the primaries fact, **even when it is declared again later** (`struct Mine { friend void ff(Mine); }; void ff(Mine);` with `ff` held by S2 holds `Mine`). Such a friend declaration cannot be respelled (a qualified friend needs an earlier declaration), and the later declarations name the entity in the class's namespace. An entity befriended so by two classes ties all three. A friend that is the entity's **only** declaration (a hidden friend) is the case with nothing declared later. Whether a friend declaration is the first is read from **the entity's redeclaration chain** (Kiln §23 gives only the written form). | `friend_first_declaration`: an unqualified friend function declaration that is the *first* declaration in this observer but not in another, with the two sides different. Pin set: the class's unit. The tie is folded over every observer, so an entity tied in one observer is on its class's side in all of them and the fold of WP-175 does not reach this refusal; it stays as the guard for a reading that is not folded. The fold checks it after the fixed point (WP-175 fix round 5): every tie link (and every S7 link, which it cannot tell apart) has both ends on one side, or the fold fails closed with `friend_first_declaration`. |

Proof obligations: a paired or retargeted directive and a retargeted
alias verify through **WP-143** (alternates): a directive that named
one namespace and now names two, or names the other view, is the case
that package was written for. A respelled using-declaration is a
spelled obligation per named entity.

## 8. The special declarations, one line each

| Construct | Rule | Notes |
|---|---|---|
| reopenings | each owned opening is treated alone by M1–M4; the basis makes them consistent | 3,953 openings in the stand-in's owned part |
| nested namespaces | follow the root structurally; views at every depth; `detail` on both sides is the normal case and R3 respells by referent | R5's exception keeps `detail::x` unqualified when `x` moves |
| `namespace legacy::a::b {` | the root token is renamed; a wrap closes once and reopens with the same nested form | Kiln §19.4: the levels share `full` and `body` |
| inline namespaces | move with the block; `inline` is repeated on reopened headers; `inline_reopening` refusal of §5.3 | R5 counts the inline namespaces of the destination |
| unnamed namespaces inside | move with the block; a pinned member inside one is wrapped like any other | `spec/verify.md`'s TU-local same-name limit fails closed |
| specialisations of a dependency's template | S1: stay; wrapped by M3; uses of moved types in their arguments are R4 (`DenseMapInfo<acme::Mine>`) | no list |
| specialisations of an owned template | move with it, wherever written; a specialisation written in a block of another file is a member of that block | |
| `extern "C"` inside the root | the entity's key is under `c_linkage` and does not change; for lookup it moves with its block like any member, unless a read-only or rebuilt file also declares it (S1) | no rule, no `kept` entry: nothing to declare |
| `operator""_x` | its uses are R6b; found through a using-directive of a literals namespace, U1 retargets or pairs the directive | a use cannot be qualified: `operator_split` otherwise |
| forward declarations in other owned headers | movers: every owned block that declares them is renamed, by the basis. Of a dependency's class: S1 through the fold | the hole: no observer in the plan sees the dependency's declaration. S2 covers functions and variables; for classes §11.1 lists `declared, never defined` |
| deduction guides | of a dependency's template: S1; of an owned one: move with it | |
| a macro that opens the namespace | §9.3 | |
| strings and comments | never edited. Strings spelling the root are listed (§11.1); `__PRETTY_FUNCTION__`-derived strings are notes (WP-112); `typeid(T).name()` and symbols looked up by mangled name change with the move and are a **stated limit**: listed, never proved | LLVM's pass names are derived from type names: §13.5 |
| closure types, local classes | no unit of their own; their side, and the namespace ADL associates with them, is their owner's | S7 |
| block-scope `extern` and function declarations (`int g() { extern int x; … }`) | the declaration names a member of the innermost enclosing namespace and cannot be qualified, so the entity and the unit whose text writes it (the function's unit; for a lambda's body, the closure's owner's) end on one side: an S7 iff tie in every observer that has such a declaration, whatever the declaration order (WP-175 fix round 8). A block declaration in a lambda owned by no declaration fails the extract closed | `llvm/lib/Transforms/Utils/LoopUtils.cpp:152` (`extern char &LoopSimplifyID;` in a function in `namespace llvm`) |
| anonymous unions at namespace scope (`static union { int au; };`) | their members are units of the union and move or stay with it | none in LLVM or libc++ |

## 9. Macros

### 9.1 What M4 has to stand on

04 defines the tiers; `spec/edits.md` §2.2 specifies them. Kiln's
preprocessing record (`kiln/spec/pp.md`; KR4, landed as its WP-2110 to
2113) gives, at the pin: every definition with an identity and source
range; every expansion with its arguments and its parent; for each
expanded token `origin()` as `File`, `Body{exp, tok}`, `Arg`, or
`Made{Paste, Stringize, …}`; for each parameter its uses with kind
`Plain`, `Stringized` or `PasteOperand`; conditionals and inclusions.
**Nothing more is needed from Kiln for tiers 0 to 2.** KR4 is met for
M4.

| Tier | Where the name's tokens are | M4 |
|---|---|---|
| 0 | the file | edited |
| 1 | a macro argument, substituted | edited, with one vote per substitution; all must agree (`spec/edits.md` §4.3). If the parameter is also `Stringized` (`assert`, `EXPECT_EQ`) and the argument needs an edit: **`refuse(pasted)`** until G-str lands (§12.3), edited after. If `PasteOperand`: `refuse(pasted)` |
| 2 | the body of a macro defined in an owned file | **edited at the definition when every expansion agrees** (§9.2) |
| 2r | the body of a macro defined in a read-only file | never edited. If the name token declares, the entity is a dependency's (S1). If it is a use that needs an edit: `refuse(macro_body)`, pin set per R-rule |
| 3, X | pasted or stringised tokens; anything else | refused |

### 9.2 Tier 2: the edit at the definition

A reference whose tokens are `Body{exp, tok}` of owned definition `d`
maps to body token range `(d, tok…)`, a **file range in the
definition**. The claim's site is that file range; the voter is the
expansion.

1. Each map job, for each expansion it sees, writes the claim the
   R-rules give at the body tokens: `replace`, or `keep` (§3.4: a keep
   is a vote).
2. **Reduce's unanimity decides**: the edit is live iff every
   expansion in every observer voted the same bytes. There is no macro
   fact and nothing about it in the basis (review 1, MF2).
3. A site that is `divergent` this way is reported **per macro
   definition**: the two readings and the count of expansions on each
   side. The entities whose expansions wanted the edit are its pin
   sets, as for any refusal.
4. **A definition no observer expands** gets no vote, is not edited
   and is reported as uncovered. A definition expanded in a read-only
   file with a moved referent is R1's refusal.
5. R12 holds across the boundary: a name whose qualifier is in the body
   and whose identifier is an argument is `crossing`, and **not a
   tier 2 reference** (WP-178 ruling 5): it writes no claim at the
   body, items 1 to 3 do not apply to it, and each expansion that
   needs an edit is refused by itself with pin set `{E}`. The report
   groups them per macro definition, as item 3 does.

Demo 2's two refused sites (`PassSupport.h:42` and `:62`, 138 and 178
observers) were this shape: a body that names an entity the same way
in every expansion. Under §9.2 they are two edits.

Proof: an edit at a definition changes every expansion; each expansion
is in some entity, and that entity's digest is compared. The spelled
obligation at a body token is answered per expansion
(`spec/verify.md` §10: `unseen` fails the run, which is what makes a
definition nobody expanded unable to slip through an edit).

### 9.3 A macro that spells the namespace

| Shape | Rule |
|---|---|
| `#define BEGIN_NS namespace legacy {` in an owned file | the body token `legacy` is the block name of every expansion. Each expansion votes M1's rename unless **its** block is all stayers in every observer (then it votes `keep`). Unanimous rename: the definition is edited, and **the stayers of each expanded block are wrapped at tier 0 in the expanding file**, with the full wrap (M4's omissions need a brace in the file): `s13` shows the form is well-formed, and one stayer no longer pins every block the macro opens (review 1, MF6). The wrap's halves spell the chain the expansion opened, from the block's Kiln row. Not unanimous (some block is all stayers): those blocks are wrapped whole instead and vote rename, so the vote is always unanimous unless an expansion's block cannot be wrapped (§5.3), which is that block's refusal. The wrap respells the expansion's header from the macro's tokens, which must be exactly `[inline] namespace name {` or its nested form (`inline` kept); any other header refuses `macro_body` at every expansion that renames (WP-194 fix round 1, ruling 4). Its runs are the fold's, over every observer (ruling 2). A refusal of an expansion of stayers that no wrap can serve pins the movers of the expansions that rename (ruling 3). "Owned" means every file of every macro token's expansion chain: the definition, each macro it goes through and each invocation (ruling 1). |
| the same in a read-only file | the block's name token is in a read-only body, so the block cannot be renamed. Its members are still owned (S1 reads the member's own tokens, which are in the expanding file), but none can leave the block: its movers are pinned with reason `macro_body`. The libc++ case. |
| `#define QUAL(x) legacy::x` in an owned file | **`crossing`** (R12, §9.2 item 5; WP-178 ruling 5, replacing revision 1's "tier 2 references; unanimous iff …"): the qualifier is in the body and the identifier in an argument, so no claim covers the name. An expansion whose referent stays (`QUAL(dep)`) needs no edit and is silent. One whose referent moves is `refuse(crossing)`, pin set `{E}`, whether or not every other expansion's referent moves too. By hand: pass the whole name (`#define QUAL(x) x`, `QUAL(legacy::mine)`), which is tier 1. A body that spells the **whole** name (`#define GET() legacy::mine`) is §9.2's tier 2. |
| `#define DECLARE(T) template <> struct legacy::Traits<T> { … }` | body tokens name a dependency's template: no edit wanted by any expansion; the arguments are tier 1. |
| an owned macro whose body is a whole stayer or mover declaration | wrapped as a unit by its invocation (§5.3). |

### 9.4 What no observer parsed

Three kinds of owned bytes are seen by no parse and therefore get no
edit and no proof:

- a conditional group skipped in every observer;
- **a macro argument that is never substituted**: in a release build
  `assert(x)` and `LLVM_DEBUG(x)` drop `x`. On LLVM that is tens of
  thousands of expressions, many naming `dbgs()` and `isa<>`;
- a macro definition never expanded; a template never instantiated is
  *not* in this list for its non-dependent names (they resolve at the
  definition).

They are the `uncovered` fact (the intersection over observers) and are
reported by file range, with, inside each range and by raw token
(review 2; review 1, MF7):

- every token that is the rule root's identifier;
- **every identifier that names an entity the move affects** in the
  observers of that file: a stayer's name inside code that moves
  (`isa`, `dbgs`, `StringRef` inside an `assert` in moved code would
  need `llvm::`), a mover's name inside code that stays;
- every **invocation of a macro whose definition the run edits**.

And beside the ranges: **owned files that no observer reads** (a
header nothing includes, a source file not in the database): they are
not edited at all.

They make the run's state `verified_with_residue` at best: each
affected token is residue `not_compiled`, or `not_planned` for a file no
observer read, exactly as `spec/edits.md` §8.4 gives for rename (WP-178
review, Q-3).

They are closed by adding a configuration (a
second `--db`), which adds observers and nothing else: claims from an
observer that sees the bytes are the only votes there. A post-image is
*verified for the configurations in the plan*, and the report says
which bytes that leaves out. This is O2.

## 10. Generated code

`spec/verify.md` §2.1 and WP-118 settle what a rebuilt file is: its
entities are owned; no edit is made in it; and a rebuilt file that
still declares an entity under the old name after the run makes its
observers unverifiable (guard RB) until the regenerated file is in the
post-image (WP-165).

TableGen output on the stand-in is of three kinds, and the survey
classifies each generated file:

| Kind | Example | What happens |
|---|---|---|
| a fragment included inside an owned block, needing no edit | enumerator lists, tables of integers | nothing: it moves with the block around its `#include`, and is the same bytes after the build |
| a fragment or file that needs requalification | generated code naming `ArrayRef`, `StringRef`, `MCInst` | derived edits |
| a file that opens `namespace llvm` itself | `X86GenInstrInfo.inc` | derived edits (M1 on its openings) |

**Derived edits.** Round 1 plans rebuilt files exactly as owned files,
into a separate section, and reduce makes a separate **derived edit
set**. Then:

1. `slip migrate apply` writes the derived edits into the overlay as
   the regenerated content of those files (WP-165's overlay form), so
   the run can be **verified before any generator is touched**.
2. The user patches the generator (for LLVM: the emitters under
   `utils/TableGen`, ~165 lines that write `namespace llvm` or
   `llvm::`, and every Support name the emitted code uses unqualified).
   The generator's own source is owned code and is migrated like any
   other; the *strings* it emits are the patch.
3. `slip migrate check-generated --post <regenerated build>` compares
   each regenerated file with the derived post-image **token for
   token** (preprocessing tokens; white space and comments ignored) and
   lists differences by generated file and by emitted line. The patch
   is right when the list is empty.
4. The final verification runs with the really regenerated files in
   the post-image.

The alternative of leaving generated code in `legacy` is X6: generated
code names `MCInst`, `MachineInstr`, `SDNode`; each such use would be a
`not_owned` refusal whose pin set is a core type, and pins cascade
(§11.3).

A derived edit that is refused (a generated use at tier 2 of a
generated macro, say) is reported with the others, marked `generated`.

## 11. The coverage report and repair

### 11.1 The survey report (round 0)

Before any edit, for the operator's real codebase as much as for LLVM:

| Section | Content |
|---|---|
| closure | read-only files that reference an entity the run would move (R1's refusals), grouped by entity: **the owned set is not closed upward**; and owned files entered only through read-only files |
| stay set | counts by reason S1–S7, and the list for S2, S4, S5 and S7 |
| declared, never defined | S2's functions and variables; classes declared and never defined in the plan (information) |
| collisions | S5, with both declarations |
| macro audit | per owned macro whose body names the root or an entity under it: the expansion count, and (from the fold) whether its expansions would vote alike; per owned macro whose body holds only the qualifier of a name completed by an argument (`crossing`, §9.2 item 5): the expansion count and the movers named; per read-only macro whose body names an owned entity under the root |
| generated | each rebuilt file's kind (§10) |
| uncovered | byte ranges no observer parsed, by cause, with totals per directory |
| strings, RTTI, symbols | owned string literals spelling the root; uses of `typeid(...).name()`, `__PRETTY_FUNCTION__`, and `dlsym`-style lookups with a literal (for a person: these change or break with the move and nothing proves them) |
| operator bridges | enumerations that get their operators through a dependency's using-declarations or templates in the old root (LLVM: the 30 users of `LLVM_MARK_AS_BITMASK_ENUM`; `BitmaskEnum.h`'s `operator\|` lives in `llvm`). They will be `operator_split` pins. The offered repair is a **pre-image bridge**: the user adds the using-declarations to the destination before the run (a resident), and the report prints them |
| ADL watch list | R11 |
| census | WP-166's indeterminate causes, as that package writes them |
| estimate | movers, stayers, edits and refusals expected, per directory |

The survey is the earliest thing of use to the real migration: it is
read-only, needs no edits format change, and tells the operator how
far the codebase is from migratable.

### 11.2 The run report (after reduce, and again after verify)

1. **Totals**: units moved, stayed (by reason), references examined,
   kept, edited, refused; sites live, divergent, contested.
2. **Refusals, grouped by cause then by the thing to fix**: per macro
   definition (not per expansion), per read-only file, per operator,
   per dependent name's template. Each group: the reason, one example
   with source lines, the count of sites and observers, and its **pin
   set** with the number of further edits the pin would cause.
3. **Divergent sites**: both readings and one observer of each.
4. **Uncovered**: §9.4.
5. **Notes**: unpaired directives (U1), mixed aliases (U3), changed
   stringised strings (G-str), name-derived strings (WP-112).
6. After verify: findings by entity, joined to the edit that touches
   the entity where there is one.

`--format json` gives the same as a document under `spec/`'s report
conventions; the text form is for a person.

**The lines the fixtures check** (WP-177 and WP-178 reviews). Beside
the groups, the text form prints one line for the run's state and one
per rejected site, and these lines are normative:

- `state <state>`: the state of `spec/edits.md` §8.5;
- `refuse(<reason>) <file>:<line>:<column> pin <e1>, <e2>, …` or
  `… pin none`, for each refused, `divergent` or `contested` site.

`<file>` is the path relative to the root of the source tree (the
directory the plan's files are under), with `/` separators, so that
the lines are the same on every host.

`<reason>` is §11.3's name. **The anchor** is the first token of the
construct the reason names:
- for a reference (R1 to R12, U1 to U4, `operator_*`, `adl_only`,
  `dependent*`, `crossing`), the reference's token: the operator token
  for an operator, and the first identifier of a qualified name;
- for a declaration or a block (§5.3, a friend's first declaration),
  the declaration's or the opening's first token;
- for a site in a macro expansion, the outermost invocation in the
  expanding file, as §4.2 places it;
- for a block refusal the fold records (`include_split`, `macro_body`,
  `unkeyed_unit`; `spec/migrate.md` §4.4), the root opening's first token,
  or the outermost invocation when a macro writes that token, whatever
  token the reason is about: `namespace NSNAME {` with `#define NSNAME
  legacy` refuses `macro_body` at `namespace` (`:3:1`), not at `NSNAME`
  (`:3:11`) (WP-193 package K3).

**Pin entries** are qualified names. A function is written with its
parameter types (`legacy::helper(legacy::Mine)`); any other entity is
written bare, **a function template included** (`legacy::call`: a pin
holds every template of that name, which is conservative). They are listed in the order of the entities' first
declarations.

### 11.3 Repair

A refused site leaves the run in one of two states, by `--on-refusal`:

- **`report`**: no edit set is applied. The report's groups are the
  work list. The user repairs and runs again; survey shards are reused,
  so a second run costs the plan round only.
- **`pin`**: each refusal's pin set joins the basis as S6 and the next
  round plans with those units staying. Pins are monotone (a round
  only adds), so the rounds reach a fixed point; the run stops with an
  error if pins pass `--max-pins` (default 2% of movers): a cascade
  means a cause that a person should fix at its root. A refusal with
  no pin set (`pin none`, below) stops the run after its round, as
  `report` does: no pin repairs it.

**The pin set** of a refusal is the smallest set of units whose staying
makes the site **need no edit, or an edit the rules can write**
(WP-178 rulings 1, 2 and 6). It is computed by the rule that refused.
It never names a unit that already stays (a stayer, a dependency's
entity, an entity outside the rule root, a context that does not
move). Where a rule's sentence and this paragraph disagree, the
rule's sentence is wrong. By the way the name was found:

- **Qualified** (`legacy::E` that cannot be respelled): `{E}`.
- **Ordinary lookup** (an unqualified name, or an operator row of
  `how` `Unqualified`, that cannot be qualified): the movers among `E`
  and `ctx(p)`; for a dependent name `E` is its found set. So `{E}`
  from a context that stays, the context alone where `E` stays or is
  outside the rule root (a global `operator==` hidden by the new
  chain), and both where both move and a nearer namespace of the
  destination would hide `E`.
- **ADL** (`how` `Adl`; R6c's lookups; a per-specialisation row of a
  read-only template). Let `N` be `E`'s pre-image namespace. The set
  is `E` if it moves, and, unless an associated entity of the site
  whose namespace is `N` stays already, **one** moving associated
  entity of the site whose pre-image namespace is `N`: the first in
  key order. One is enough: ADL searches `N` as soon as one associated
  entity is in it ([basic.lookup.argdep]/3). If there is no such
  entity, the refusal has no pin set.
- **ADL turned off** (R6a (ii), where the call cannot be qualified):
  `ctx(p)`.
- **A greedy template** (R6a (iii), R6b (ii)): as those rules say.

A refusal whose set comes out empty prints **`pin none`**
(`operator_unknown` in most of its forms; a dependent name that is
captured, R5, which no pin cures). It is repaired by hand.

A pin prints by **the name a `stay` takes** (the policy name of
`spec/migrate.md` §4.2: qualified by its namespace path, `legacy::f()`
for a member of an inline root as for any other), so the work list can
be pasted into the policy; and a site refused **for several reasons**
prints one line per reason, each with the site's pin set (WP-193 fix
round 2, N-B1 and N-B2).

How each kind of refusal is repaired:

| Refusal | By hand | By the tool |
|---|---|---|
| `macro_body`, not agreed | change the macro so its expansions agree (take the name as a parameter), or qualify inside the body | re-run: the token is then tier 1 or agreed |
| `macro_body`, read-only macro | nothing to edit; decide what stays | `stay` in the policy, or `pin` |
| `not_owned` | widen `--owned`, or accept that the entity stays | `stay`, or `pin` |
| `operator_split`, `implicit_split` | move or keep the operator with its operands; or write the call explicitly | `stay` for the function or for the operand's type; S4 usually prevents it |
| `adl_only` | rename the friend, or declare it at namespace scope so that it has a qualified name | `stay` for the calling function, or `pin` |
| `operator_unknown` | write the operator as a qualified call; name one function in place of an overload set; a using-declaration for the operator (the WP-3722 form) | none while the set or the directive is unknown (`pin none`), except the ordinary-lookup form; KM1 and WP-3722 remove the reason |
| `dependent*` | qualify by hand, then re-run: the name is then qualified and R3 applies | after G-dep, none needed for the unsplit case |
| `conditional_split`, `crossing`, `mixed_*` | split the declaration or move the `#if`; for a name split between a macro's body and its argument (§9.3), pass the whole name | re-run; for the macro form, `pin` of the entity named |
| `alias_view` | declare the chosen view of the namespace before the alias, or write the uses through the alias in full | `stay` for the units reached through the alias that move (the alias then keeps the view it named) |
| `divergent` | the two configurations see different code at one place; edit so they agree | re-run |
| `contested` | one configuration's claim is `replace` and another's `keep` (R2(0) in one, R4 in the other: `spec/edits.md` §5.4); edit so they agree | the rejected `replace`'s subjects, whose `stay` takes it away (WP-193 fix round 4, OPEN-1; `spec/migrate.md` §8.3); `pin none` when it has none (until then always: WP-178 review, W-1) |
| finding after verify at an arrival (R11) | `stay` for the arriving function | re-run from the plan round |

A hand edit is ordinary source change: the next run parses the new
pre-image. A hand edit *of the post-image* (repairing after apply) is
verified by `slip verify` against the original pre-image with the
edit's entities declared `changed` by the user, as for any run today.

## 12. Verification

### 12.1 What the run declares

Written by `slip migrate` from the basis into `Declared`
(`spec/verify.md` §2), as `slip declare` lines so that the user can
read and re-run them:

| Field | Content |
|---|---|
| `rules` | one: `relocate legacy => :: acme` (written, as the spec has it, as the rule that undoes it) |
| `files` | the run's owned, read-only and rebuilt lists |
| `kept` | §4: the stay set minus the entities that are a dependency's in every observer that declares them. Written as `stayer @<key>` lines, **verbatim**, one per key of `StaySetPart.kept` and `local_kept`: the writer decides nothing about a key; `slip declare` covers each (its own key, its owner's, or itself `unfit`) and verify proves it or rejects the run (WP-220 fix round 4, `spec/verify.md` §2.3, `spec/migrate.md` §5.2 contract E1) |
| `existing`, `existing_local` | the **residents**, from the existing fact: program-wide ones by key, local ones by key and file (WP-144's two classes; 2b's `slip declare` line; WP-172's per-file lists at scale). The verifier maps an entity iff it is owned and not existing; a namespace holding a resident stays in its own view and its moved members get a view unit. |
| `tokens` | G-dep's entries for qualified dependent names (§12.3) |
| `changed`, `created`, `removed` | **empty.** A migration changes no entity. The generator patch's emitter functions are the user's own `changed` entries, in the user's own run. |

Every requalified name is a `spelled(K, text)` piece; `unseen` fails
the run.

Two WP-144 rules the run must respect: a **probe that aborts** makes
its unit indeterminate, never verified, so the census pre-check
(§13.2) is run *with* the existing lists; and a collision between an
existing and a moved entity across observers is not verified, which
is why S5 keeps the mover out.

### 12.2 How the packages in flight fit

| Package | What M4 needs it for | Needed by |
|---|---|---|
| WP-140, WP-141 (merged) | two views of one namespace; namespace reference readings | everything |
| **WP-143** alternates | U1's paired and retargeted directives, U3's aliases: a directive or alias that named one namespace and now names the other view or both | rung 1 (every `.cpp` has `using namespace llvm;`) |
| **WP-144 2b** | the `existing` line of `slip declare` | rung 1's planted-destination variant; the real case |
| **WP-172** | `existing` over a large owned set without one list per observer | the real case; rung 3 only if the destination is planted |
| **WP-150 stage 3** | the joined ownership lists: S1 over every observer is *the same fold*; the migration's ownership fact reads its `made` and `fixed` | round 0 |
| **WP-154** | the token machinery G-dep extends | rung 1 (templates calling `cast<>` on dependent arguments) |
| **WP-156** | names inside `decltype` and `sizeof` operands are requalified and must be answerable | rung 3 |
| **WP-118**, **WP-165** | rebuilt files, and regenerated content in the overlay | rung 3 |
| WP-166 (done) | the census pre-check | every rung |
| WP-112 | name-derived strings are notes | every rung |

### 12.3 The gaps to "LLVM verified", and what closes each

| | Gap | Closed by |
|---|---|---|
| **G-dep** | **A qualifier added to a dependent name.** WP-154 covers a dependent token *respelled for a rename*; a spelled obligation answered by an unresolved name fails. `cast<T>(v)`, `make_range(a, b)`, `handleErrors(...)` with dependent arguments in owned templates must become `llvm::cast<T>(v)`. | Package M4-V2b (trusted base; designed in `notes/m4-trusted-base-gaps.md`): a `Declared.tokens` entry "qualified by namespace `N`", accepted when (i) the post-image qualifier is non-dependent and denotes `N` under the rules, (ii) the pre-image found set at the definition equals the post-image found set under the rules, (iii) every recorded instantiation's digest is equal (already compared), with WP-154's witness rule for a pattern no observer instantiates. |
| **G-pat** | **A pattern whose definition-context found set differs, with nothing edited.** A template pattern's digest holds the lookup set of a dependent call or operator at the definition (`oper_lookups`, the unresolved lookup's set). A moved template's new chain is `acme`, which in any real destination declares `operator==`, `swap`, `begin`: the set differs, and **every moved template with a dependent operator would be a finding** (review 1, MF3, `s12`). | Package M4-V2a (one design with G-dep and G-str): a difference in a pattern's found set is accepted when **every recorded instantiation's selection at that node is equal** under the rules, and a **witness rule** holds: at least one instantiation in some observer, else the pattern is listed `unwitnessed` (a note by default; a finding under the strict flag WP-154 defines). The difference itself is counted in the report. A pattern whose post-image does not compile (`s12` (b)) is R6b (i)'s refusal in the plan and a post-image error otherwise. A type-dependent operator in a pattern that no observer instantiates is never a refusal of the plan (R6b; WP-178 ruling 3): if its set differs, it is this row's `unwitnessed`. |
| **G-str** | **An edited argument that is also stringised.** gtest's `EXPECT_EQ(a, b)` and, with assertions on, `assert(e)` substitute the argument *and* make a string of it. Requalifying inside changes the string, so the holder's digest differs. | Package M4-V3 (trusted base, design first): a string literal that Kiln marks `Made{Stringize}` is digested with the argument's tokens inside applied edit ranges replaced by a marker, pre- and post-image alike; each such string is a note in the report, and a finding under `--strict-strings`. Precedent: WP-112. Without it, unit tests and every assertion build fail to verify. |
| G-kept | The `kept` list at scale, written from the basis and checked against `spec/verify.md` §9.2's `direct` and `kept_via`. | Package M4-V1. |
| G-op | `slip_kiln::written` leaves out the `Operator` and `UdSuffix` roles (a WP-163 note). R6b reads them. Not trusted base: the digest already has every callee. | Package M4-R3a. |
| G-ins | Insertions in the edits format, reduce, apply, and the overlay. | Package M4-F1. |
| G-gen | Derived edits and the generated check. | Package M4-G1, on WP-165. |
| G-hole | Of the three ownership holes of `spec/verify.md` §9.2, **the guard-skipped inclusion can be closed now**: Kiln's inclusion table has `SkippedOnce` and `SkippedGuard { def }` at the pin (the specification's sentence that Kiln's WP-2111 lacks it is stale). The other two remain; S2 and the survey's lists narrow them. | Package M4-V4 (trusted base): the ownership walk reads skipped inclusions; `spec/verify.md` corrected. |
| G-cfg | Bytes no observer parsed (§9.4). | a second database; rung 4 |

## 13. The LLVM milestone run

### 13.1 The ladder

| Rung | Owned | Read-only | Observers | Purpose |
|---|---|---|---|---|
| 0 | the fixture family `tests/transform/migrate/` and the pitfall rows of 03 §7 | per fixture | – | every rule, every refusal, each ending in `slip verify` |
| 1 **leaf** | `include/llvm/ObjCopy`, `lib/ObjCopy`, `tools/llvm-objcopy`, `tools/llvm-dwarfutil`, `unittests/ObjCopy` | everything else under `llvm/` | about 40 | the whole pipeline on real code in minutes; `llvm::object::` and `llvm::objcopy::` exercise nested views. Variant 1p plants `namespace mason { … }` declarations through a pre-image overlay to play the populated destination. |
| 2 **middle** | an upward-closed slice without generated code that needs edits, chosen by the survey's closure section (candidate: `ExecutionEngine` and its users) | the rest | about 200 | wraps and stayers at volume; pins; the report |
| 3 **milestone** | all of `llvm/` except the read-only part | `include/llvm/ADT`, `include/llvm/Support`, `lib/Support`, `include/llvm/Demangle`, `lib/Demangle`, `include/llvm-c`, the build tree's `include/llvm/Config`; `unittests/ADT` and `unittests/Support` are read-only users of nothing owned and are left out of the plan | 2,779 minus the read-only part's own (about 2,400) | M4's exit: verified, builds with clang, `check-llvm` passes |
| 4 | rung 3 with a second database, assertions on | as rung 3 | twice rung 3 | O2 |

The read-only set of rung 3 is closed downward (measured: ADT,
Support and Demangle include only each other, `llvm/Config` and
`llvm-c`). The owned set must be closed **upward**: everything that
uses a mover is owned or the mover is pinned. That is why clang
cannot be read-only in a run that also builds it: rung 3's plan and
build leave clang out (`LLVM_ENABLE_PROJECTS` empty for the build;
`--observers 'llvm/**'` for the plan).

Rung 1's unit-test observer needs G-str; until M4-V3 lands, rung 1 runs
without `unittests/ObjCopy` in the plan *and* in `--owned` (it is then
a read-only user, and the survey's closure section shows what it pins:
a useful first test of pins).

### 13.2 Pre-checks, in order

1. `cargo xtask corpus` state: the pinned source, the build tree, the
   database.
2. **Census** (WP-166) over the plan's observers: clean, or every
   indeterminate cause listed and accepted with `--accept` as
   `spec/harness.md` §6.5 has it. An observer that is indeterminate
   pre-image cannot be verified post-image.
3. **Survey** (round 0): closure empty or its pins accepted; policy
   entries all resolve; macro audit read; generated files classified.
4. **Baseline build and `check-llvm`** of the *pre-image* in the same
   configuration, recording the set of failing tests (expected empty).
5. Kiln defects found by the census go to the Kiln agent in a batch,
   with reproductions, before the run; none is worked around.

### 13.3 Build and test of the post-image, on this host

- Where: `/build/slip-helper/m4/` (the build volume; about 745 GB
  free). Never the workspace mount, never `/tmp`.
- Source: the post-image written by `slip migrate apply --tree`, with
  the companion patches (§13.5) applied on top as a recorded patch
  series.
- Configure: as the corpus (`bench/corpora.toml`: clang-19, C++17,
  Release, targets X86 and AArch64, tests on), with
  `LLVM_ENABLE_PROJECTS` empty and `LLVM_USE_LINKER=lld`.
- **Parallelism is set by CMake job pools, not by the jobserver**:
  ninja 1.12.1 does not join the make jobserver. `LLVM_PARALLEL_COMPILE_JOBS=8`
  and `LLVM_PARALLEL_LINK_JOBS=1` (2 only after the baseline shows the
  room). The harness takes 8 tokens from the shared jobserver for the
  whole build and gives them back after, so that other builds see the
  load; **no Slip job runs during a build**.
- Run: `ninja`, then `ninja check-llvm` with `LIT_OPTS=-j8`. Both in
  the background, with the log in the workspace's `.build/`.
- **The baseline comes first and is measured**: the pre-image build
  and `check-llvm` give the wall time, the peak memory of the cgroup
  and the failing set. The post-image budget is the baseline's figures
  plus 20%; the post-image build is not started on a guess.
- Compare: the post-image's failing set with the baseline's. The exit
  criterion is *no test fails that passed before*.
- Cost to expect before measuring: **2 to 3 h per build** and 0.5 h
  per test run; two builds and two test runs: 5 to 7 h; 15 to 25 GB
  per build tree.

Harness: `cargo xtask corpus migrate --rung N [--build] [--accept …]`,
on the pattern of `corpus rename`.

### 13.4 Budgets

Demo 2's record, for comparison (LLVM with clang, 4,061 observers):
map 13,098 CPU-s at `-j 4` (3.2 s per observer; peak RSS 834 MB);
verify 59,708 CPU-s (14.7 s per observer; peak 1.64 GB); reduce 1.1 s
for 7,964 claims; the `-j 8` run mapped all 4,061 observers in 2,763 s
(5.4 worker-seconds per observer, a contention factor of 1.69 over
`-j 4`) and reduced in 12.5 s. (The brief's "46.6 min" is that whole
run, not `lib/Support` alone.)

Rung 3, about 2,400 observers at `-j 8`. Worker-seconds are as
measured at `-j 8` for map; verify's 20 is a `-j 4` figure and its
wall time carries the 1.69:

| Stage | Budget per observer | Wall | STOP if |
|---|---|---|---|
| survey | 5.5 worker-s | 28 min | over 45 min |
| plan round | 7.5 worker-s | 38 min | over 60 min |
| reduce | – | 15 min | over 30 min |
| apply | – | 5 min | over 15 min |
| verify | 20 worker-s × 1.69 | 125 min | over 180 min |
| **Slip, one pass** | | **about 3.5 h** | **over 5 h** |
| each pin round | re-maps the affected observers only | under 40 min | more than 3 rounds |
| build and test, twice | | 5 to 7 h (§13.3) | baseline plus 20% |

**Memory is budgeted as the sum over the workers, not per job times
eight** (2.2 GB × 8 would be 17.6 GB, over the 16 GiB cgroup):

| Stage | `peak_rss_sum` budget | Largest single job | STOP if |
|---|---|---|---|
| survey, plan round | 8 GB (Demo 2 averages about 0.8 GB per worker) | 1.5 GB | sum over 11 GB |
| verify | 11 GB | 3 GB | sum over 13 GB |
| reduce, fold | 4 GB | – | over 6 GB |

The per-job figure is not a promise the design can make from the
parse alone: it is bounded by `slip`'s own memory budget, which admits
a job only when the budget has room for its estimate and holds back
workers otherwise. The run is given `--memory 13G` on this host; the
harness records `peak_rss_sum` and `peak_rss_max` per stage, as it does
for `corpus rename`.

Expected volumes on rung 3 (to be measured at rung 1 and corrected):
10⁸ claims before collapse (`keep` votes included), 10⁶ to 10⁷ live
sites, a basis under 50 MB in all. A run past a STOP line is a defect,
not a slow day.

### 13.5 The companion patches for LLVM

What Slip does not and should not write, kept as a reviewed patch
series in the harness:

1. **The emitters** (`utils/TableGen`): the strings they emit, checked
   by §10's token comparison.
2. **Strings that spell the namespace**: `PassInfoMixin::name()` strips
   `"llvm::"` from a type name derived from `__PRETTY_FUNCTION__`; with
   the passes in `mason::` the lit tests that match pass names would
   fail. The survey's strings section finds these (the count is a few
   hundred lines; most are diagnostics that no test matches).
3. Any hand repair of a refused site, each with the entity it changes.

Each patched function is declared `changed` in the final verification.
`check-llvm` is the test of these patches; `slip verify` is the test of
everything else.

## 14. Scale

### 14.1 What is per what

| Per | What | Bound |
|---|---|---|
| observer | one parse per round; facts and claims linear in the preprocessed size; memory = the parse plus the basis (mapped, shared) | Demo 2's map plus the rule walk |
| owned file, per distinct result | the claims and raw facts of the file as one observer computed them, **stored once per distinct content** | the number of distinct results per header is small (usually 1 to 3) |
| owned file | `capture(F)`; the uncovered intersection | proportional to conflicts |
| entity | one stay-set row if it stays; nothing if it moves | stayers only |
| macro definition | one row per body token that wants an edit | |
| run | one basis; one edit set; one derived edit set; one report | |

### 14.2 Claim and fact blobs

A widely included header yields the same claims and the same raw facts
in almost every observer that includes it. Stored per observer, rung 3
writes 10⁸ claims of which 10⁶ are distinct, and the real codebase a
hundred times that. So a map job writes the claims and the facts of
each owned file it reads as **content-addressed blobs** (named by the
digest of their own bytes), and its shard lists the blobs by name, as
WP-172 does for owned lists. Reduce and the fold read each distinct
blob once and count votes by multiplicity.

This removes duplicate **storage and reduce work**, not map work:
every map job still computes the claims of every header it reads,
because they depend on the declarations made before the include and
not only on the macro state (review 1), and then finds that the blob
exists. No cache keyed by an "include context" is proposed: there is
no cheap key that is sound.

### 14.3 What must never be quadratic

| Never | Instead |
|---|---|
| observers × sites held in reduce | blobs by multiplicity; sorted merge; `spec/edits.md` §5.6's O(C log C) on distinct claims |
| a destination identifier set per observer held in the basis, or one over every observer | the names fact is per file blob; the fold intersects per file; the basis keeps only the intersections, sharded by file |
| directives × tokens in a translation unit (U1) | one pass builds one position-sorted table per unit; a directive is a position in it |
| one basis file read whole by every map job | parts per owned file; a job loads the parts of the files it reads |
| a pin round that re-maps everything | each shard records the basis entries it consulted, **negative lookups included** (a sorted list of key digests asked for, found or not); a round re-maps the observers whose list meets the changed entries |
| the stay set consulted by scanning | a sorted table, binary search per reference; S4's fixed point runs on stayers' signatures only |
| one `kept` or `existing` list per observer | WP-172's per-file lists |
| the uncovered report as observers × ranges | intersection folded in file order |
| per-reference work in the fold | facts are per entity, per file or per macro; references appear only in claims |

Per-observer cost is the parse; nothing in the plan grows with the
number of *other* observers. The fold and reduce are sort-merge over
distinct blobs and parallelise by file.

## 15. What 08 must take

By the coordinator's ruling, 09 owns the requalification specification
and 08's §6 is a pointer to §4, §6 and §7 here (revision 4 of 08,
`230c289a`, already carries the banner; it names this file
`09-m4-migration.md`, and the file is `09-namespace-migration.md`); 08 keeps its API
surface (`spell`, `requalify`, `reopen`, `insert_using_directive`,
`expect_relocated`, `expect_kept`, `expect_existing`, `namespace_in`)
and its mechanism. Review 2 of 08 revision 2
(`.build/design-api-v1/review2-findings.md`; each shape compiled under
clang in `review2/*.cpp`) routed its rule defects here. Every one is
fixed in the rules above; the table says where, and each shape is a
fixture of M4-H1a or H1b.

### 15.1 Review 2's findings

| Finding | Shape | Fixed by |
|---|---|---|
| MF4 | `r2a_qualifier_first`, `inline_ns2`: a kept `Y::X` finds `acme::Y`; `S::v` finds `acme::__1::S` | R2: the **first identifier** of every kept name, qualified or not, is tested against `capture(F)`; R3 then writes `::Y::X` |
| MF5 | `r5_nested_merge`: `log(1.5)` in `legacy::sub` binds to the dependency's `acme::sub::log(int)` | R5 (c1): every namespace on the new chain that exists pre-image, nested merges included |
| MF6 | `r6a_adl_suppressed`: a dependency's object `acme::f` turns ADL off | R6a (ii): a non-function of that name on the context's new chain means the call is qualified; (iii) and revision 1 handle arriving candidates by the greedy test and digest equality |
| MF7 | `r6b_builtin_enum`: `acme::operator\|` template beats the built-in for a moved enum | R6b (ii): `opcapture`, applied to built-in callees too |
| MF7, second part | identifier-level R5 on operators refuses every `==` and `<<` | R6b (iii): **stated choice**: only the greedy-template shape is refused; every other arrival is kept and proved by digest equality, because the alternative is either refusing everything or doing overload resolution in the plan. R6c likewise |
| MF8 | `udir_qualified`, `udir_in_namespace`: an inserted directive changes `::Foo`, later blocks of `M`, and `M::Foo` | U1 (ii): every identifier token after the directive in the translation unit, qualified ones included, in every file; a captured token outside the directive's own file means no directive |
| MF9 | `r3_components`: `acme::X` finds `other::acme::X` | R3 (components dropped only where the remaining first identifier is free) and R10 with (c5) |
| MF10 | WP-144 | residents (§2); the existing fact; `existing` and `existing_local` in §12.1; mapped = owned && !existing; S5 for the cross-observer collision; the census with the lists for the probe-abort rule. 08's `expect_existing` writes the same lists, and `relocate_namespace` contributes them from the fact; 08's R1a STOP on this is resolved |
| MF12 | inline children | the closure of §2, used by (c1), (c2), (c4) |
| should-fix, `stays()` | `rangefor_begin`; dependency templates; hidden friends; operators with no old-root parameter; pointer and template-argument types | S4 as rewritten (associated set by the language's rule; hook names; uses found by ADL alone; the three outcomes), R1's template clause, R6c |
| should-fix, macros | stringised argument; old-root tokens under `NDEBUG` | §9.1 tier 1 (`pasted` until G-str); §9.4's token list |

### 15.2 Other changes against 08's rule text (revision 2's, kept unchanged in revision 4)

| 08 r2 | Change | Why |
|---|---|---|
| **R6b**, **KR12** | Operators and literal operators **have rows** at the pin (Kiln `spec/ast.md` §18.13, its WP-2820); 08 and review 1 state the pin wrongly. The rule reads them. Lookups with no token become **R6c**. KR12 shrinks to KM1 and KM2 of §16. The mutation "an operator use not examined because it has no reference row" becomes "because the role is filtered out". | fact |
| **R5** | The set is **per owned file, over the observers of that file**, not over every observer; the namespace-merge exemption. | X4; and every `detail::x` would be qualified |
| **R4** | Always the full path from the root; never "a sibling's name". | a relative form's meaning depends on which views an observer has |
| **R3** | An alias component follows **U3**, a fold. 08 says the alias declaration "is requalified like any other reference", but its referent is a namespace with two views. | wrong edit otherwise |
| **R6a** | The condition is on **entities** (callee and associated classes on one side), not on namespaces moving "together". A hidden friend that would need qualifying is refused. | namespaces do not move; members do |
| **R9** | Decided by the found set at the definition; proved by **G-dep**; refused while split or ADL-only. Not "until WP-154": that package does not cover an added qualifier. | §12.3 |
| **R1** | A reference in a read-only file to a mover is a **refusal with a pin**, not a silent skip; and the template clause. | the owned set must be closed upward |
| new **R10, R11, R12** | the written root; arrivals; whole names only | not in 08 |
| new **U1–U4** | directives with the declared-before condition and the reach of MF8 (08 §6.4 item 5 leaves an undeclared old root to the post-image parse); using-declarations split; aliases by fold; unqualified friends that redeclare | not in 08, or left to the parse |
| "An owned operator stays with its operands" | **S4**, with S2, S5 and S6: `refactor::stays` must compute the same stay set | one stay set for both paths |

### 15.3 What must agree in output, whatever the mechanism

Rechecked against 08 revision 4. Its §9 (the copy ledger, the three
classes of site, holes and typed claims) does not touch a migration:
08 §9.1 keeps "`requalify`, `spell` and `identifier` edits get no
hole", and 08 §16.1 says the M4 milestone needs no `D` package. That
stays true under this document with **one condition 08 must state**:
the insertions of a wrap and of a paired directive are not sites
either. A wrap's braces are in no entity's digest and its members are
proved by their keys; a paired directive is proved by WP-143 and by
the digests of everything after it.

1. **`reopen`** (08 §4.9) lowers to §5.1's form: runs defined on the
   file's bytes, ended by any directive; one brace per opening as
   written; M4's rule for the root's opening only; headers repeated by
   copy; the insertion format of §5.4 with its `side` and `rank`
   values. One routine (M4-M1b) does this for both paths.
2. **`insert_using_directive`** produces U1's result. 08's guard
   ("captures nothing") becomes U1's *safe*.
3. **Decision lists** are 08's mechanism (X1 rejects them for the
   native path only). Resolved, they must equal the definite claims
   under the basis. 08's facts are API contributions on top of M4-F2's
   engine; 08's rounds sit on M4-C1's.
4. **`expect_kept`**, **`expect_existing`** and **`expect_relocated`**
   call the one declared writer (M4-V1).
5. **`spell` and `requalify`** bind the one rule engine (M4-R1a, R1b,
   R2, R4, R6) as host calls. 08's R1b, R1c and R2 are bindings and
   their tests are H1's.
6. **G-dep, G-pat and G-str** are trusted-base changes that 08's
   `requalify` depends on as much as the native path.
7. 08 §6.6's table of refusal drivers is replaced by §11.3's.
8. **`refactor::stays`** in L2 must compute S1 to S7; with raw facts
   that is the same fold.

## 16. Requests to Kiln (drafts)

For the coordinator to send, in the form of [05](05-kiln-interface.md)
§3. Each stands alone; "today" is Kiln at `040bc36bf`. M4 **waits for
neither**: each has an interim that refuses, fail-closed.

| Id | Request | Today | Size |
|---|---|---|---|
| KM1 | **Operator entries: built-in selections, `both`, and the ADL associated set.** (a) For a written-reference entry of role `Operator` or `UdSuffix` (`spec/ast.md` §18.13): record `how` as `both` when ordinary lookup and ADL each found the chosen function, and record the associated set (`adl_set`: namespaces, classes, enumerations) exactly as §18.7 does for a named call, including for rewritten comparison candidates and the reversed form. This is Kiln's backlog item WP-2920; the request is to schedule it. (b) **A row when overload resolution for an operator expression with an operand of class or enumeration type selects a built-in candidate**, with `how = builtin` and the same associated set: today only a dependent specialisation can be `builtin`, so a tool cannot tell "a built-in was chosen" from "no row". Slip needs both to decide whether an operator use survives when its operands' namespaces part and whether a template in the new namespace could now be chosen instead. | Entries exist for user-declared callees with `how` = `member`, `adl` or `unqualified`; no `both`; `adl_set` is empty for operators; no row for a built-in selection. Slip's interim walks the tree and computes the associated set from canonical operand types. | M |
| KM2 | **Records for lookups that have no token.** A table, keyed by the node that caused the lookup, with the fields of a written-reference entry (chosen function, `how`, the directive it was found through, the associated set) for: `begin` and `end` of a range-based `for`; `get`, `tuple_size` and `tuple_element` of a structured binding; the conversion function or converting constructor of an implicit conversion; `operator new` and `operator delete` chosen for a `new` or `delete` expression where no token names them; `operator co_await`, `await_transform`, and the promise type's lookups of a coroutine; the calls in a defaulted comparison's body. A lookup that found a member or a builtin still gets its row (so that absence means "not recorded", never "member"). | The tree shows the construct and, for most, the function chosen; nothing records how it was found or what was associated. §18.13 lists these as not recorded. | M |

**Withdrawn** (review 1 found both at the pin): revision 0's KM3
(using-declarations: `Ast::using_shadows` and `using_named`, the
`found` shadow, and §18.7.3's directive for a qualified lookup are
there, so `mixed_using` is gone from the rules) and KM4 (skipped
inclusions: `SkippedOnce` and `SkippedGuard { def }` are in the
inclusion table; M4-V4 uses them).

Not requested, for the Kiln agent's planning: **lookup at a point**
("what would unqualified name `i` find at place `p`"), which would let
R5 and R11 qualify less.

To report with the batch as a note, not a request: Slip's
`spec/verify.md` says Kiln's WP-2111 has no record of a guard-skipped
inclusion; that sentence is Slip's and is stale. Nothing for Kiln to
do.

Order of need: KM1 (removes R6b's tree walk and `operator_unknown`),
KM2 (removes `implicit_split` over-refusals).

Reported and confirmed as a defect, not a request: **Kiln WP-3722**
(the directive missing from an operator row inside a class that
declares a member operator of the same name). R6b's second interim
(below §6.2's table) holds until Slip's pin has it.

## 17. The package plan

Sizes: S under 400 lines changed, M 400 to 1,200, L beyond; no package
here is L except M4-H3. **TB** = trusted base (independent review
before merge, mutation run required). Every package runs the full
`cargo xtask ci` on its branch with `main` merged in, and stops for a
ruling rather than widen its scope. Common STOP: a check that cannot
be made exact (it must refuse, and the refusal is the deliverable); a
Kiln defect (report it, do not work round it). Cost guides are for the
package's own tests unless a rung is named. Every id carries the
prefix **`M4-`** (08 has its own F1, F2, C1, G1, P1, V1–V3, R1, R2);
the coordinator assigns WP numbers.

The native transform lives in `crates/slip_refactor/src/relocate/`;
the rule engine in `crates/slip_refactor/src/requalify/`, a library
whose entry is "reference, unit, basis → keep, bytes or refusal with
pin set", with no knowledge of who calls it.

### 17.1 The merged shared-package list (for 08 to point to)

One implementation of each, owned as below. 08's packages named in the
last column do not implement the thing again: they bind it, add API
on top, or consume its format.

| # | Shared piece | Owner | What 08 does |
|---|---|---|---|
| 1 | The survey (round 0) | **M4-S0** | nothing; M4-C1 and every rung need it |
| 2 | The insertion format (`spec/edits.md`; reduce, apply, overlay); TB for its obligations part | **M4-F1** (WP-174) | E2b and E8 lower to it |
| 3 | The facts section, blobs, the fold engine, the basis | **M4-F2** (WP-175) | 08 F1 (and F2, F3 on it) are API contributions on top: a transform's own facts are more rows in the same section, folded by the same engine |
| 4 | Rounds and the store | **M4-C1** | 08 F5 (the `reduce` entry and rounds) on top |
| 5 | Operator and literal-operator roles in `slip_kiln::written` | **M4-R3a** (WP-176) | used through the engine |
| 6 | **One Rust rule engine**: R1–R12, U1–U4 | **M4-R1a, R1b, R2, R4, R6** | 08 R1b, R1c and R2 bind it as host calls (`spell`, `requalify`, `insert_using_directive`); no second implementation, no second test list |
| 7 | The declared writer (`rules`, `files`, `kept`, `existing`, `tokens`); TB | **M4-V1** | 08 R1a's `expect_relocated`, `expect_kept`, `expect_existing` call it |
| 8 | G-dep, G-pat, G-str; TB | **M4-VD** (WP-179; design), **M4-V2a-0**, **M4-V2a**, **M4-V2b**, **M4-V3** | depends on them |
| 9 | One wrap and header-copy routine | **M4-M1b** | 08 E8 (`reopen`) calls it |
| 10 | The fixture family as the shared oracle; the equality test | **M4-H1a** (WP-177), **H1b** (WP-178), **H1c**, **M4-EQ** | 08 L2 is tested against them |

### 17.2 Order and the critical path

```
wave 1:  M4-F1  M4-F2  M4-R3a  M4-H1a  M4-H1b  M4-VD  (M4-V4 when a seat is free)
wave 2:  M4-S0  M4-M1a  M4-M1b  M4-R1a  M4-R1b  M4-V1   then M4-V2a-0, M4-V3, and M4-V2a, M4-V2b as WP-154 lands
wave 3:  M4-C1  M4-R2  M4-R4  M4-R5  M4-R6  M4-P1  M4-H1c
wave 4:  M4-H2  M4-G1  M4-SC1  M4-H3  M4-EQ
```

**Critical path to rung 1:** F1, F2, R3a, H1a, H1b → S0, M1a, M1b,
R1a (with the interim `refuse(dependent)`), R1b, V1 → C1, R2, R4 → H2;
with WP-143 landed. **To rung 3:** plus VD → V2, V3 → R6; R5, H1c, G1,
SC1, H3; WP-150 stage 3, WP-156, WP-165.

**Early for the operator's real migration**, in this order: S0 (the
survey runs on the real codebase as soon as F2 exists and says how far
it is from migratable); the verify-side packages already in flight
(WP-143, 144 2b, 172, 150 stage 3) and V1, V2, V3, V4, because with
them a migration made *by any means* can be verified; then the plan
side.

**Can be cut right after this revision:** M4-R3a, M4-VD, M4-F1,
M4-F2, M4-H1a, M4-H1b, M4-V4. **Cut:** M4-F1 = WP-174, M4-F2 =
WP-175, M4-R3a = WP-176, M4-H1a = WP-177, M4-H1b = WP-178, M4-VD =
WP-179, M4-V4 = WP-180 (`docs/wp/`); the reviews' shapes are in
`docs/design/notes/m4-shapes/`. (Review 1 held F2 and H1b for the
amendments; they are in: raw facts, the observer list, S4's facts,
negative consulted entries; the scope exemption and the rest of §6
and §7.)

### 17.3 Wave 1

**M4-F1 (WP-174). Insertion claims** (M; **TB** for the obligations part;
**critical path**; shared #2)
- Does: §5.4 in `spec/edits.md` (format, reader guards, reduce order,
  apply, overlay), `slip check`; a `spelled` piece in an insertion
  reaches `spec/verify.md` §10's obligations as one in a `replace`
  does.
- Needs: nothing.
- Tests: `insert-before-after-order`, `insert-rank-order`,
  `insert-unanimous`, `insert-divergent`, `insert-inside-replaced-contested`,
  `insert-travels-with-copy`, `insert-at-directive-refused`,
  `insert-indent-own-line`, `insert-spelled-obligation-holds`,
  `insert-spelled-obligation-unseen-fails`, format guard rows for each
  new field.
- Mutations: rank ignored in apply; `after` written after `before`; an
  insertion inside a replaced range kept; an insertion not carried by a
  copy of its neighbour; an inserted spelled piece with no obligation
  recorded.
- STOP: any need to change what a `replace` site key is; any overlay
  version question beyond adding a kind.
- Cost: reduce and apply within 2% of the recorded figures on `corpus
  rename` (no insertions there).

**M4-F2 (WP-175). Raw facts, blobs, the fold, the basis** (M; **critical
path**; shared #3)
- Does: §3.3 as an engine: the shard section; per-file content-addressed
  fact blobs (§14.2); the fold as a reduce mode with S1–S7 and the
  per-file decisions written against an interface the rule packages
  fill; the basis format in parts with its root digest and its
  observer list; `basis_stale` (content, missing observer, incomplete
  preprocessing); the consulted list with negative lookups. It ships
  the ownership, defined, members, primaries, existing and observer
  facts; the others arrive with the packages that use them, as rows of
  the same section.
- Needs: nothing (reads WP-150's lists as they are on `main`; stage 3's
  join replaces the local fold when it lands).
- Tests: `fold-ownership-two-observers`, `fold-declared-only`,
  `fold-members-disposition-mixed`, `fold-s7-primary-stays`,
  `fold-existing-two-classes`, `fold-uncovered-intersection`,
  `fold-policy-change-no-resurvey`, `basis-digest-stable-under-observer-order`,
  `basis-stale-content`, `basis-stale-observer-missing`,
  `basis-stale-preprocessing-incomplete`, `consulted-negative-lookup-remaps`,
  a fixed point on a three-step chain.
- Mutations: fold order-dependent; `basis_stale` not raised when one
  fact changes; a missing observer folded as "saw nothing"; a negative
  lookup not recorded; a fact filtered by the stay set in map.
- STOP: a fact that cannot be written without a decision (return it:
  the fold must take the raw form).
- Cost: fold of 2,400 synthetic shards under 60 s and 2 GB.

**M4-R3a (WP-176). Operator and literal-operator roles in `slip_kiln::written`**
(S; **critical path**; shared #5)
- Does: stop filtering `Operator` and `UdSuffix`; expose `how`, the
  directive, the found-in scope, the using-shadow and the associated
  set for every role; the tree walk of operator expressions with class
  or enumeration operands and the associated-set computation from
  canonical types (R6b's input).
- Needs: nothing.
- Tests: one per §18.13 form; `builtin-selection-enum-operands-walked`,
  `assoc-set-template-argument`, `assoc-set-base-and-enclosing`,
  `assoc-set-pointer-array`, `assoc-set-unknown-type-reported`;
  rename's suites unchanged.
- Mutations: a role dropped; a member operator reported as ADL; a
  template argument's namespace left out of the set; an unknown type
  treated as having no associated entity.
- STOP: any Kiln row that contradicts §18.13 (a Kiln defect).
- Cost: written-reference table build within 5% on `lib/Support`.

**M4-H1a (WP-177). Fixtures: moving declarations, and review 2's shapes** (M;
**critical path**; shared #10)
- Does: `tests/transform/migrate/<case>/` with pre-image, policy,
  expected edit set or refusal, expected verify verdict, **written from
  this document before the transform exists**: §4 and §5 (about 40
  cases), review 2's ten shapes (all but `b3_memset` and `xf_bool_to_enum`) with their `static_assert`s, and the
  runner (skips cases whose package has not landed; fails on an
  unexpected pass).
- Needs: nothing. Each expected post-image is checked with
  `clang++-19 -fsyntax-only`.
- STOP: a case this document does not determine: return it as a
  question, do not choose.

**M4-H1b (WP-178). Fixtures: the rules** (M; **critical path**; shared #10)
- Does: §6 and §7 (about 60 cases, one per rule clause and refusal),
  review 1's `s01` to `s13`, 03 §7's hazards 1 to 16 as migrations,
  variant 1p's planted hazards as small cases.
- Needs: nothing. STOP as H1a.
- After its STOPs (WP-178 rulings 1 to 6, §20): the cases named in
  §20's table, in place of the six it left out; `s5-allow-overload`
  is dropped.

**M4-VD (WP-179). Design: G-dep, G-pat, G-str** (S, design seat; **TB design**;
**critical path**; shared #8)
- Does: one specification for the three gaps of §12.3, as additions to
  `spec/landed/edits/WP-154.md`, `spec/verify.md` §10 and
  `spec/digest.md`: entry forms, acceptance conditions, witness rules,
  the notes and strict flags, the fail-closed cases.
- Needs: WP-154's merged design.
- STOP: G-dep's condition (ii) or G-pat's per-instantiation selection
  needs a Kiln fact §18.9 or §18.12 does not give; G-str's marker rule
  could hide a string change outside an applied edit range.

**M4-V4 (WP-180). The guard-skipped inclusion** (S; **TB**)
- Does: the ownership walk reads `SkippedOnce` and `SkippedGuard`;
  `spec/verify.md` §9.2's hole and its stale sentence corrected.
- Needs: nothing.
- Tests: `skipped-guard-readonly-would-declare`, `skipped-once`,
  `skipped-owned-no-effect`.
- Mutations: a skipped read-only inclusion ignored.
- STOP: a case where the skipped file's declarations cannot be known
  from another observer's shard (state the limit; do not parse it).

### 17.4 Wave 2

**M4-S0 (WP-192). The survey** (M; **critical path**; **early value**; shared
#1)
- Does: round 0 and §11.1: the remaining raw facts (signatures,
  adl-uses, names, root-entities, shadows, directives with the
  per-unit table, aliases, uncovered, strings and RTTI), the report,
  `slip migrate survey`.
- Needs: M4-F2, M4-R3a.
- Tests: one fixture per report section;
  `survey-policy-entry-names-nothing`, `survey-closure-readonly-user`,
  `survey-uncovered-affected-identifiers`, `survey-file-no-observer-reads`,
  `survey-typeid-name-listed`, `survey-bitmask-enum-bridge-printed`,
  `survey-directive-table-one-pass`; rung 1's survey as a corpus test.
- Mutations: a read-only user of a mover not reported; an S2 entity
  that some observer defines listed; an uncovered range reported
  though one observer parsed it; the directive scan restarted per
  directive (a counter test).
- STOP: fact blobs over 2 MB in total for any rung 1 observer.
- Cost: within 10% of the census parse; rung 3 survey under 28 min.

**M4-M1a (WP-193). Moving declarations: dispositions and renames** (M;
**critical path**)
- Does: M1, M2, M5, M6; the block dispositions from the fold;
  `macro_body` and `crossing` for block names; pin sets.
- Needs: M4-F2.
- Tests: `move-block-renamed`, `move-nested-form`,
  `move-all-stayers-untouched`,
  `move-out-of-line-qualifier`, `move-unnamed-inside`,
  `move-extern-c-inside`,
  `move-braces-from-macro-refused`; each ending in `slip verify`.
- Mutations: the header of a mixed block left unrenamed; an all-stayer
  block renamed; a nested opening inside a renamed block renamed.
- STOP: two observers under one basis writing different claims for the
  same bytes.
- Cost: map within 10% of rename's on `lib/Support`.

**M4-M1b (WP-194). Wraps: the shared wrap and header-copy routine** (M;
**critical path**; shared #9)
- Does: M3, M4, runs, the wrap across openings, header copies,
  `#include` at member level, macro-invocation members, the refusals
  of §5.3; one routine with the signature 08's `reopen` needs.
- Needs: M4-F1, M4-F2, M4-M1a.
- Tests: `move-all-stayers-with-skipped-group-before`,
  `move-all-stayers-with-skipped-group-after`, `move-two-observers-agree`
  (all three write wraps; moved from M4-M1a by the WP-177 ruling),
  `move-stayer-middle`, `move-stayer-first-no-empty-block`,
  `move-stayer-last`, `move-run-of-two`, `move-run-broken-by-if`,
  `move-run-broken-by-include`, `move-nested-chain-wrap`,
  `move-nested-form-one-brace`, `move-deep-first-full-wrap`,
  `move-attribute-repeated`, `move-inline-repeated`,
  `move-inline-reopening-refused`, `move-inline-mismatch-refused`,
  `move-member-with-ifndef-ok`, `move-macro-invocation-member`,
  `move-mixed-expansion-refused`, `move-readonly-include-wrapped`,
  `move-include-split-refused`, `move-conditional-split-refused`.
- Mutations: a stayer's bytes moved; a run spanning a directive; the
  reopened header without its attribute; an empty root block written;
  a wrap half without its group; M4's omission applied below the
  root's opening.
- STOP: as M1a.

**M4-R1a (WP-195). The rule engine: R1 to R4, R7, R12** (M; **critical path**;
shared #6)
- Does: the engine's interface and §6 for names found by ordinary
  lookup: the scope exemption R2(0), R2(a) to (d), R3, R4 with its
  path rule, R1 with pin sets, the spelled pieces, `keep` votes; **the
  interim `refuse(dependent)`** for every dependent name that needs an
  edit.
- Needs: M4-F2, M4-R3a.
- Tests (H1b): `…-r2-local-scope-kept` (`s11`, both halves),
  `…-r2a-kept`, `…-r2b-both-move`, `…-r2c-directive`, `…-r3-two-views`,
  `…-r3-leading-colons-kept` (R3's alias component is tested by
  M4-R4's `alias-mixed-uses-respelled`),
  `…-r4-target-stays`, `…-r4-context-stays`, `…-r4-template-id-cxx17`,
  `…-r4-unnamed-namespace-omitted`, `…-r4-inline-namespace-omitted`,
  `…-r1-readonly-user-refused`, `…-r12-crossing`, `…-keep-vote-written`,
  `…-dependent-interim-refused`; pipeline cases `two-view`,
  `dependency-keeps-old-root`.
- Mutations: the capture test applied to a name found in a class
  scope; an inherited member call qualified; a relative spelling; a
  read-only reference edited; no `keep` written at an examined site.
- STOP: a rule that would have to guess what lookup does.
- Cost: under 1 s per unit for 300,000 references.

**M4-R1b (WP-196). Capture: R5, R10, R11** (M; **critical path**; shared #6)
- Does: `capture(F)`, `opcapture(F)` and `opcapture_all(F)` (R6b's
  interims) in the fold from the names, root-entities and shadows
  facts; their use by R2 to R4; S5, hidden friends' names and the
  function-against-non-function match included.
- Needs: M4-F2, M4-S0's facts (developed against fixtures), M4-R1a.
- Tests (H1b): review 2's `r2a_qualifier_first`, `inline_ns2`,
  `r5_nested_merge`, `r3_components`; `…-r5-captured-in-other-observer-of-file`,
  `…-r5-not-captured-by-unrelated-observer`, `…-r5-namespace-merge-exempt`,
  `…-r5-directive-in-destination`, `…-r10-root-shadowed`,
  `…-r11-arrival-owned`, `…-r11-arrival-readonly-refused`,
  `s5-function-other-overload-not-collision`, `s5-same-signature-pinned`,
  `s5-class-by-name`, `s5-function-template-same-key-pinned`,
  `s5-function-template-other-constraint-not-collision`,
  `s5-function-against-object-pinned`,
  `s5-hidden-friend-against-object-pins-class`; pipeline
  `new-root-already-used`.
- Mutations: R5 from this unit only; R5 over all observers; the
  namespace exemption applied to a class; a missing `::` under R10; S5
  matching functions by name.
- STOP: capture for one file over 10⁴ identifiers on rung 1p (the
  rule is then too coarse for a populated destination: return the
  list).

**M4-V1 (WP-197). The declared writer** (M; **TB**; **critical path**; shared
#7)
- Does: §12.1: `rules`, `files`, `kept`, `existing`, `existing_local`
  from the basis, as `slip declare` lines; an interface 08's
  `expect_*` call.
- Needs: M4-F2; WP-144 2b.
- Tests: `kept-s2`, `kept-s4`, `kept-s7`, `kept-pin`,
  `kept-dependency-in-other-observer`, `kept-not-listed-when-dependency-everywhere`,
  `stale-when-kept-missing`, `existing-program-wide`,
  `existing-local-by-file`, `resident-collides-with-mover-pinned`,
  `probe-abort-indeterminate`.
- Mutations: a `kept` entry for a mover; an S1 entity seen as owned in
  one observer left out; a local resident listed program-wide.
- STOP: any disagreement with `spec/verify.md` §9.2's `direct` and
  `kept_via`.

**M4-V2a-0. The relaxed-pair core** (S–M; **TB**; **critical path**; shared #8; WP-187)
- Does: `notes/m4-trusted-base-gaps.md` §1.1 to §1.4 and §5.1. No verdict changes.
- Needs: M4-VD reviewed.

**M4-V3. Stringised arguments** (M; **TB**; **critical path** for rung 1's unit-test observer; shared #8; WP-188)
- Does: G-str for spelled obligations (§4 there), `OVLY` 2.
- Needs: M4-V2a-0.

**M4-V2a. Pattern found sets** (M; **TB**; **critical path**; shared #8; WP-189)
- Does: G-pat (§3 there), and the operator join of Kiln §18.13.7.
- Needs: M4-V2a-0; WP-154 stage 1 on `main`.

**M4-V2b. Dependent qualification** (M; **TB**; **critical path**; shared #8; WP-190)
- Does: G-dep (§2, §1.5 there); token claims in stringised arguments.
- Needs: M4-V2a; WP-154's stages 1 to 3 on `main`.

### 17.5 Wave 3

**M4-C1. `slip migrate`: rounds, policy, store** (M; **critical
path**; shared #4)
- Does: §3.1, §3.2: the command and subcommands, the policy file,
  rounds in the store, `--on-refusal`, `--max-pins`, `--memory`, pin
  rounds re-mapping by consulted entries.
- Needs: M4-F2, M4-S0, M4-M1a, M4-R1a.
- Tests: `migrate-end-to-end-small`, `migrate-policy-stay`,
  `migrate-policy-moves-overrides-s2`, `migrate-policy-unknown-entry`,
  `migrate-report-stops`,
  `migrate-pin-fixed-point`, `migrate-pin-remaps-negative-consulters`,
  `migrate-max-pins`, `migrate-resurvey-not-needed-on-policy-change`,
  `migrate-basis-stale-on-source-change`, `migrate-failed-observer-fails-round`.
- Mutations: a pin dropped between rounds; a round reusing shards of
  another basis; exit status 0 with refusals under `report`; a failed
  observer skipped.
- STOP: any change to `spec/edits.md` §10's protocol beyond new
  commands.

**M4-R2. ADL, operators, implicit lookups; S4** (M; **critical path**;
shared #6)
- Does: R6a, R6b, R6c with R6b's two interims (the unknown set; the
  directive of Kiln WP-3722); S4 (a) and (b) in the fold from the
  signatures and adl-uses facts; the pin sets of §11.3 by route.
- Needs: M4-R1b, M4-R3a.
- Tests (H1b): `adl-home-is-associated-kept`, `adl-callee-moves-arg-stays-qualified`,
  `adl-hidden-friend-refused`, `adl-hidden-friend-greedy-kept` (`s02`),
  `adl-both-kept-by-context`, `adl-suppressed-by-object` (review 2's
  `r6a_adl_suppressed`), `adl-greedy-in-home-refused` (`s01`),
  `adl-greedy-elsewhere-qualified`, `operator-member-kept`,
  `operator-s4-stays-kept`, `operator-split-refused`,
  `operator-hidden-by-nearer-namespace-refused` (`s12` (b)),
  `operator-builtin-greedy-refused` (`r6b_builtin_enum`),
  `operator-arrival-nontemplate-kept-and-verified`,
  `operator-unknown-operand-refused`, `operator-rewritten-comparison`,
  `udl-through-directive` (needs M4-R2 and M4-R4: U1 retargets the
  directive), `range-for-adl-begin-split-refused`,
  `range-for-member-kept`, `rangefor_begin` (the hook stays),
  `binding-get-split-refused`, `implicit-conversion-kept`,
  `s4-assoc-namespace-not-side` (`s10`), `s4-pointer-parameter`,
  `s4-template-argument`, `s4-dependency-template`,
  `s4-no-root-parameter-moves`, `s4-use-holds-callee`,
  `s4-use-holds-function-template`,
  `requalify-r1-readonly-template-adl-split-refused` (the callee
  stays), `readonly-template-adl-split-refused` (an owned function
  template held by one use and parted from another),
  `operator-dependent-uninstantiated-not-refused` (also needs M4-V2a:
  the residue is G-pat's), `operator-udir-unknown-refused` (verified
  once the pin has Kiln WP-3722, which WP-191 brings).
- Mutations: "same side" used for "namespace of an associated entity";
  an ADL call left unqualified when a non-function of its name is on
  the new chain; a built-in operator expression not examined; a
  range-`for` skipped; S4 applied once and not to a fixed point.
- STOP: an implicit lookup the tree does not show at all: list it for
  KM2; it must be refused by construct, not skipped.

**M4-R4. Directives, using-declarations, aliases, friends** (M;
**critical path**; shared #6)
- Does: §7.
- Needs: M4-F1, M4-S0 (the directives and aliases facts), M4-R1b;
  WP-143 for the verify half of its tests.
- Tests (H1b): `directive-none-moves-untouched`, `directive-paired`,
  `directive-retargeted`, `directive-destination-undeclared-qualifies`,
  `directive-captured-in-own-file-respelled`,
  `directive-captured-declaring-name-ignored`, `directive-block-scope-reach`,
  review 2's `udir_qualified` and `udir_in_namespace` (both
  `unpaired`), `using-decl-respelled`, `using-decl-split`,
  `using-decl-captured-refused` (`s03`), `using-decl-class-scope`,
  `alias-retargeted`, `alias-kept`, `alias-mixed-uses-respelled` (also
  R3's alias component),
  `alias-in-moved-block-respelled-from-root` (`s04`),
  `friend-qualified`, `friend-unqualified-redeclares`,
  `friend-hidden-moves-with-class`; and WP-175 re-check l's `zzl_u3_*`
  tree (WL1: `namespace L = ::legacy::in;` reaching the keyless `rf`
  and a moving `P`; policy `none`, both observer orders), every image
  compiled, linked and run: the alias as written, which must keep the
  stayers' view; the `_dep` variant, where a dependency declares
  `acme::in::rf` (the movers' view would compile and call it); and the
  alias of an alias (`namespace L2 = L;`). And the review of WP-175's
  follow-ups' two shapes (WF1), each with a `_dep` variant: (a) an
  alias in an owned file outside the rule root's namespaces
  (`namespace GL = legacy::in;` at file scope, `GL::rf(0)` and
  `GL::P{}`), which WK2 never ties; (b) an alias of an alias whose
  inner alias has its own keyed use (`namespace L2 = L;`, `L2::rf(0)`
  and `L::P{}`): `L` must keep the stayers' view. And a
  directive reaching the keyless `rf` and a moving `P`
  (`using namespace legacy::in;`), which must not be retargeted.
- Mutations: a pair inserted before the destination is declared; a
  retarget when a stayer is reached; an alias decided from one
  observer's uses; a kept alias whose first identifier is captured; an
  alias decided from its reached keys alone (`reached_unkeyed`
  ignored); the flag set only for an alias WK2 ties; reach credited to
  the alias written in the qualifier and not to its chain; a directive
  retargeted with `reached_unkeyed` or `before_unkeyed` set.
- STOP: a directive case whose verification WP-143 does not cover:
  return it with the fixture.

**M4-R5. Macros: tier 2 at the definition; uncovered ranges** (M)
- Does: §9.2 to §9.4.
- Needs: M4-R1a, M4-M1b.
- Tests (H1c): `macro-body-unanimous-edited`, `macro-body-divergent-reported-per-macro`,
  `macro-never-expanded-uncovered`, `macro-opens-namespace-renamed`,
  `macro-opens-namespace-stayer-wrapped-in-file` (`s13`),
  `macro-opens-namespace-readonly-pins`, `macro-crossing`,
  `macro-arg-pasted-refused`, `macro-arg-stringised-refused-until-gstr`,
  `macro-both-body-and-arg` (`s09`), `uncovered-unsubstituted-argument`,
  `uncovered-lists-affected-identifiers`, `uncovered-edited-macro-invocation`,
  `uncovered-closed-by-second-database`; Demo 2's two `PassSupport.h`
  sites as a corpus test.
- Mutations: an edit at a definition with one dissenting expansion; an
  expansion in another observer ignored; an unparsed argument not
  reported; one stayer pinning every block of the macro; a name split
  between body and argument given a vote at the body.
- STOP: a body token whose file range in the definition Kiln's record
  does not give exactly.

**M4-R6. Dependent names** (M; **critical path** for rung 3; shared
#6)
- Does: R9, replacing R1a's interim.
- Needs: M4-R1b, M4-V2b.
- Tests (H1b): `dependent-found-set-stays-qualified`,
  `dependent-split-refused`, `dependent-split-context-moves-refused`,
  `dependent-adl-at-instantiation-refused`,
  `dependent-uninstantiated-witness`, `dependent-no-edit-empty-set-kept`
  (`s08`), `dependent-operator-pattern-accepted` (`s12` (a); also needs
  M4-V2a).
- Mutations: a dependent call qualified though an instantiation found
  its callee by ADL alone; a kept dependent name refused for an empty
  found set.

**M4-P1. The report and repair** (M)
- Does: §11.2, §11.3: grouping, pin sets with their costs, JSON form.
- Needs: M4-C1.
- Tests: one per group kind; `report-groups-by-macro-not-expansion`;
  golden reports for rung 1.
- Mutations: refusals listed per expansion; a pin set that does not
  make its site edit-free (checked by re-planning in the test).

**M4-H1c. Fixtures: macros, generated code, pipelines** (M; shared
#10)
- Does: §9 and §10's cases, the end-to-end pipelines, the golden
  survey and run reports.
- Needs: nothing to write; STOP as H1a.

### 17.6 Wave 4 (the corpus)

**M4-H2. `xtask corpus migrate`: the ladder** (M; **critical path**)
- Does: §13: rungs 1 to 3 and variant 1p with its planted hazards, the
  pre-checks, the measured baseline, post-image build and
  `check-llvm` under job pools, the budgets recorded and enforced.
- Needs: M4-C1, M4-V1; WP-143 merged.
- STOP: any budget line of §13.4 passed; any pre-image test failure; a
  build started without a measured baseline.
- Cost: rung 1 under 10 min without the build.

**M4-G1. Derived edits and the generated check** (M; **critical
path** for rung 3)
- Does: §10.
- Needs: M4-C1; WP-165.
- Tests (H1c): `generated-fragment-untouched`,
  `generated-derived-edits-verify`, `generated-check-token-equal`,
  `generated-check-lists-difference`.
- Mutations: a derived edit written into the source edit set; white
  space counted as a difference; a missing token not listed.

**M4-SC1. Claim blobs** (M; before rung 2's first full run)
- Does: §14.2 for claims (facts are blobs from M4-F2).
- Needs: M4-C1; measured on rung 1 first.
- Mutations: votes not multiplied; a blob named by anything but its
  content.
- Cost: reduce input for rung 2 at least 10 times smaller; rung 3
  reduce inside §13.4.

**M4-H3. LLVM's companion patches** (L; **critical path** for rung 3)
- Does: §13.5, driven by G1's check and by `check-llvm`.
- Needs: M4-G1, M4-H2, rung 2 passed.
- STOP: an emitter whose output cannot be made token-equal without
  restructuring the emitter (return it; the alternative is a pin).

**M4-EQ. The equality test against 08's L2** (S; when 08's L2 lands)
- Does: both paths on the H1 fixtures and on rung 1; edit sets byte
  for byte.
- STOP: any difference: it is a defect in a binding or in §6; it goes
  to both designers.

The in-flight packages keep their own plans; this plan adds nothing to
them but when they are needed (§12.2).

## 18. Open questions

For the operator: O1 to O6 of §1.3. The coordinator's ruling is that
the defaults stand until answered.

For the coordinator:

1. **R6b (iii)**: operators and functions that arrive as candidates
   are proved by digest equality and not predicted, except the
   greedy-template shape. If no finding may appear only at verify
   time, the alternative is to refuse every operator use whose name
   the destination declares, which on a real destination is most of
   them.
2. **The file's name**: 08 revision 4's banner says `09-m4-migration.md`.
   This file is `09-namespace-migration.md` (06 and the README link
   it); 08's designer should correct the banner, or the coordinator
   renames at merge.
3. **Rung 2's slice** is to be chosen from the survey; `ExecutionEngine`
   is a guess.
4. **The M4 exit criterion** in 06 says "an owned subset of LLVM".
   This design reads it as rung 3 and leaves assertions-on (rung 4) to
   the operator's answer to O2.
5. **Answered 2026-11-28 (O4: stay; revisit on the survey's count).** **S2's default** changes the result on the real codebase visibly
   (O4); it should be confirmed before M4-S0 is briefed.
6. **`keep` votes** multiply the claim count (§13.4's 10⁸). If rung 1
   shows the blobs do not absorb it, M4-SC1 moves before M4-C1.

## 19. Changes in revision 1

Review 1 of 09 found no blocker; all eight must-fixes and all
should-fixes were accepted.

| Review 1 | Change |
|---|---|
| MF1 scope exemption | R2(0); §6.1's found-in scope; U1 (ii)'s classes |
| MF2 facts depend on decisions | §3.3 rewritten as raw facts; the fold applies S1–S7; the macro fact dropped for reduce's unanimity (§9.2) |
| MF3 pattern digests | G-pat (§12.3), packaged as M4-V2a (G-dep in M4-V2b) and designed in M4-VD; R9 refuses only names that need an edit; R6b (i)'s hiding test |
| MF4 S5 by name | functions by key, the rest by name |
| MF5 hidden friends | R6a (iii): greedy test or digest equality; `adl_only` only where a rule would qualify |
| MF6 one stayer pins every macro block | §9.3: edit at the definition plus tier 0 wraps in the expanding file |
| MF7 uncovered report | §9.4: affected identifiers, invocations of edited macros, files no observer reads |
| MF8 no input for built-in operators | R6b's tree walk and the fail-closed associated set; M4-R3a; KM1 (b) |
| associated-namespace test | S4, R6b (i), R6c use "home is the namespace of an associated entity" |
| U2 capture; U3 in a moved block; §6.4 | `using_captured`; alias targets are names under R2/R3/R10; §6.4 rewritten for a populated destination |
| silent non-voters | `keep` is a vote (§3.4), in blobs |
| specialisations tied to primaries; closure types | S7 |
| `#include` in a block; `inline` mismatch; nesting; unnamed and inline paths | §5.3, `inline_mismatch`, M3 and M4 reworded, R4's path rule |
| failed observers; negative consulted entries | the basis's observer list (§3.3); §3.2, §14.3 |
| include context | §14.2: blobs by content; no cache |
| survey additions | §11.1: RTTI and symbol lookups, operator bridges |
| F1 trusted base | marked for its obligations part |
| KM3, KM4 exist at the pin | withdrawn; `mixed_using` gone; M4-V4 closes the guard-skipped hole |
| scale | U1 one pass per unit; the basis sharded by file |
| budgets | §13.3, §13.4: `peak_rss_sum`, the 1.69 factor, job pools, lld, a measured baseline, 2 to 3 h per build |
| package list | §17.1's merged list; `M4-` ids; M1, R1 and H1 split; S0, H1, R3a and the dependent interim on the critical path |
| notes | `LLVM_YAML_IS_SEQUENCE_VECTOR` corrected (§5.3); U4 reads the redeclaration chain; 08 revision 4 rechecked (§15.3) |

## 20. Rulings on WP-178's questions

WP-178 (M4-H1b, the fixtures of §6 and §7) left six cases out because
two readings of this document gave different expected outcomes. Each
is settled here and in the text it cites. The C++ behaviour each rests
on was checked with `clang++-19 -std=c++20`.

| | Question | Ruling | Where |
|---|---|---|---|
| 1 | The pin set of an ADL split in a dependency's template; whether S4 reads the signature or the use for an owned function template | The ADL pin set of §11.3: the callee if it moves and one associated entity that must stay beside it. S4 has two tests, (a) by signature and (b) by use, and (b) reads the use's associated set. R1 cites R6a (i), not (ii) | S4, R1, §11.3, §3.3 |
| 2 | The pin set of `adl_only` | `{ctx(p)}`: only R6a (ii) can ask to qualify a hidden friend | R6a, §11.3 |
| 3 | A dependent operator in a pattern nobody instantiates; what the walk "does not know" | Not refused: tested per recorded instantiation, G-pat's `unwitnessed` otherwise. The unknown types are the closed list U1 to U7; what an unknown set allows and its pin set are fixed; the fallback for Kiln WP-3722 is beside it | R6b and the paragraph after §6.2's table, §12.3, §16 |
| 4 | `allow-overload` after matching by key | Withdrawn, with nothing in its place. S5 also matches a function by name against non-functions, and counts hidden friends | §3.1, S5 |
| 5 | `#define QUAL(x) legacy::x`: `crossing` or a divergent tier 2 | `crossing`, at each expansion that needs an edit, with no vote and no unanimity | R12, §9.2 item 5, §9.3, §11.1 |
| 6 | R9's pin set when the context moves; R6b (i)'s when `E` is outside the rule root | By route, from §11.3: `dependent_split` pins the movers of the found set; the interim and `dependent_adl` add the context; an operator found by ordinary lookup pins the movers among `E` and the context | R9, R6b (i), §11.3 |

The cases, with what each expects (`expect.txt` in WP-178's form; a
refusal with no pin set prints `pin none`):

| Case | Pre-image, in short | Expected | Package |
|---|---|---|---|
| `requalify-r1-readonly-template-adl-split-refused` | read-only `dep::call<T>` calls `hook(x)`; read-only `legacy::hook` template; owned `legacy::Mine`; `dep::call(legacy::Mine{})` | `refuse(not_owned)` at `hook` in the read-only file, `pin legacy::Mine` | M4-R2 |
| `s4-use-holds-callee` | the same template; owned `legacy::hook(const Dep &)`, `Dep` a dependency's; `dep::call(legacy::Dep{})` | verified; `hook` stays (S4 (b)), a sibling moves | M4-R2 |
| `s4-use-holds-function-template` | owned `template <class T> int hook(const T &)` in `legacy`; `dep::call(legacy::Dep{})` | verified; `hook` stays (S4 (b): the use's set is `{Dep}`, the signature's is empty) | M4-R2 |
| `readonly-template-adl-split-refused` | the same, and `dep::call(legacy::Mine{})` with an owned `Mine` | `refuse(not_owned)` at `hook` in the read-only file, `pin legacy::Mine` (`hook` is held by the `Dep` use and cannot follow `Mine`) | M4-R2 |
| `adl-hidden-friend-refused` | owned `legacy::C` with a hidden friend `describe`; owned `legacy::sub::g()` calls `describe(C{4})`; a dependency's object `acme::sub::describe` | `refuse(adl_only)` at the call, `pin legacy::sub::g` | M4-R2 |
| `s5-hidden-friend-against-object-pins-class` | the same friend; the object is `acme::describe` | verified; `C` stays (`collides`) | M4-R1b |
| `operator-unknown-operand-refused` | `other::Out{1} << legacy::manip` at global scope, `manip` an overload set over an owned `legacy::Tag`, the operator an owned `legacy::operator<<(other::Out, int (*)(Tag))` | `refuse(operator_unknown)` at `<<`, `pin none` (U2; the callee is found by ADL alone) | M4-R2 |
| `operator-dependent-uninstantiated-not-refused` | owned `legacy::twice<T>` returns `a + a`, never instantiated; a dependency's `acme::operator+(Q, Q)` | `verified_with_residue` (`pattern_unwitnessed`); no refusal; without the dependency's operator, verified | M4-R2, M4-V2a |
| `operator-udir-unknown-refused` | `legacy::ops::operator==(other::P, other::P)`, `using namespace ops;` in `legacy`, used inside `legacy::Box`, which declares a member `operator==` | `refuse(operator_unknown)` at `==`, `pin none`, until the pin has Kiln WP-3722; verified after | M4-R2 |
| `s5-function-template-same-key-pinned` | `template <class T> int pick(const T &)` in a dependency's `acme` and in owned `legacy` | verified; `legacy::pick` stays (`collides`) | M4-R1b |
| `s5-function-template-other-constraint-not-collision` | the same, the owned one constrained | verified; it moves and both are declared in `acme` | M4-R1b |
| `s5-function-against-object-pinned` | a dependency's object `acme::f`; owned `legacy::f(int)` | verified; `legacy::f` stays (`collides`) | M4-R1b |
| `migrate-policy-unknown-entry` | a policy with `allow-overload legacy::swap` | the run's error `policy: allow-overload legacy::swap: unknown entry` | M4-C1 |
| `shape-s09-macro-both` | owned `#define QUAL(x) legacy::x`; `QUAL(dep)` in a read-only file, `QUAL(mine)` in an owned one | `refuse(crossing)` at the owned `QUAL`, `pin legacy::mine`; nothing for `QUAL(dep)` | M4-R5 |
| `dependent-split-context-moves-refused` | `dependent-split-refused` without its policy: `call` moves | `refuse(dependent_split)`, `pin legacy::helper(legacy::Mine)`; its interim twin `refuse(dependent)`, `pin legacy::helper(legacy::Mine), legacy::call` (first-declaration order, §11.2) | M4-R6; M4-R1a |

`s5-allow-overload` is dropped. No case already written changes: the
pin sets of `hazard-05`, `binding-get-split-refused`,
`range-for-adl-begin-split-refused`, `operator-split-refused`,
`operator-hidden-by-nearer-namespace-refused` (question 6's second
half: confirmed, the context alone) and the `dependent-*` cases are
what §11.3 gives by route.
