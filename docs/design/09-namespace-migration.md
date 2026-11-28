# 09 — The namespace migration: milestone M4, from today's code to the LLVM run

Status: **design (2026-11-28)**, for review. It is the native design of
`relocate_namespace` and the one specification of the requalification
rules that the native transform and the L2 library of
08 (`08-transform-api-v1.md`, on the branch `des/api-v1` and not yet
on `main`) share. Nothing here is built. Where this
document and a file under `spec/` disagree, `spec/` describes what is
built and this document says what a package will change.

Every statement is marked by its section: §1 lists what is **decided**,
what is **rejected** and what is **open for the operator**. Facts about
Kiln are at the pin `040bc36bf`; facts about 08 are about its revision 2
(`des/api-v1` at `01da46d0`).

Names used throughout: the run moves the owned part of the root
namespace `legacy` to `acme`. On the stand-in, `legacy` is `llvm`.

## 1. The decisions

### 1.1 Decided

| | Decision | Where |
|---|---|---|
| D1 | The user runs **`slip migrate`**: a native transform in `slip_refactor`, driven in **rounds**. Round 0 surveys and edits nothing; round 1 plans under a **basis**; later rounds exist only to take in pins. | §3 |
| D2 | **Basis-proved planning.** Everything a map job cannot know alone (what stays, which identifiers a file must qualify, which namespace aliases are retargeted) is a fold of per-observer *facts*, frozen in a content-addressed basis. Map jobs write **definite claims** under a named basis; reduce recomputes the fold from the round's own shards and refuses the round (`basis_stale`) if it differs. No guard is resolved in reduce on the native path. | §3.3 |
| D3 | **The unit that moves or stays is a namespace-scope member declaration.** Members of a class go with the class. | §4 |
| D4 | **What stays** is computed, never matched by text: dependency entities over every observer (S1), entities never defined in the plan (S2), the user's list (S3), operators that would be lost to their operands (S4), collisions with the destination (S5), pins (S6). | §4 |
| D5 | **A block is split in place.** The block's name token is renamed; each run of staying members is wrapped where it stands with a close and a reopening. No declaration's bytes move. | §5 |
| D6 | **Insertion** enters the edits format as a claim kind (M4 needs it for the wraps and the paired directive). One format, shared with 08. | §5.4 |
| D7 | **One rule set, R1–R12 and U1–U4,** for what is written at a use. It builds on 08 revision 2's R1–R9, corrects them, and takes in every rule finding of 08's second review (§15 lists each). | §6, §7 |
| D8 | **Qualification is per use.** A use of a staying entity from moved code is written `legacy::X`. Slip adds no directive, alias or using-declaration to the destination namespace. | §6.3 |
| D9 | An owned `using namespace legacy;` is **kept and paired** with `using namespace acme;` when it is needed and provably harmless; otherwise the uses are qualified. | §7 |
| D10 | **Macros:** tier 0 and 1 are edited; tier 2 is edited **at the definition** when every expansion in every observer asks for the same bytes; everything else is refused and reported **per macro**. | §9 |
| D11 | **Generated files are never edited as source.** Slip plans the edits they need as *derived edits*, uses them to verify, and checks the user's generator patch against them token for token. | §10 |
| D12 | A refusal names the **pin set** that would make its site need no edit. `--on-refusal report` (the default) stops with the work list; `--on-refusal pin` adds the pins to the basis and runs another round. | §11 |
| D13 | The run **declares** one namespace rule, the `kept` list, the files and the existing lists, and nothing else: no `changed`. Every requalified name carries a spelled obligation. | §12 |
| D14 | Two gaps in the trusted base are on the critical path and get packages: **added qualification on a dependent name** (G-dep) and **an edited argument that is also stringised** (G-str). | §12.3 |
| D15 | The LLVM run is a **ladder** of four rungs; the milestone is rung 3: the 2,779 observers under `llvm/`, with ADT, Support and Demangle read-only. clang is not in it. | §13 |
| D16 | Claims are stored once per **(file, include context)**, not once per observer. Nothing in the design is observers × sites in memory. | §14 |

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
| O3 | A **bridge header**: may the user supply declarations in `acme` (`namespace acme { using legacy::Status; }`) that the rules then treat as existing, so that fewer uses are qualified? | Not in M4. Per-use qualification is always right. |
| O4 | Entities **declared in owned code and defined in no observer** stay by default (S2). Right for a dependency's functions redeclared by hand; wrong for dead declarations, which then keep the old name. | Stay, listed in the report; the policy file can say `moves`. |
| O5 | The new root's name on the stand-in. | `mason`: a namespace LLVM does not have. Rung 1 has a variant that plants declarations in it to play the populated destination. |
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
  allow-overload legacy::swap                          # overrides S5 for a function
  adl-hook serialize                                   # adds a name to S4's list
  ```

  An entry that names nothing in any observer is an error of the run
  (`policy: <entry> names no entity`), found in round 0.
- Subcommands: `slip migrate survey` (round 0 alone), `slip migrate
  plan` (to the edit set and the report), `slip migrate apply`, `slip
  migrate verify`. `slip migrate` with none runs them in order and
  stops where §11 says.

### 3.2 Rounds

| Round | Map job per observer | Reduce | Result |
|---|---|---|---|
| 0 **survey** | parse; write the **facts** section; no claims | fold the facts to basis B₀; write the survey report (§11.1) | `basis.0`, the pre-checks of §13.2 |
| 1 **plan** | parse; write facts again and **claims under B₀** | fold the facts and compare with B₀ (`basis_stale` if different); reduce the claims (`spec/edits.md` §5) | the edit set, the derived edits, the refusals with their pin sets |
| r > 1 **pin round** | as round 1 under B₍r−1₎, only for observers whose shard consulted a changed basis entry (§14) | as round 1 | the same; ends when a round adds no pin |

Round 0's parse is the census parse the workflow already has (WP-166):
`slip migrate survey` writes the census record too, so the survey costs
no parse the user would not have run. Survey shards are keyed by the
observer's inputs and not by the policy: changing the policy file
re-folds and re-plans, and does not re-survey.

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
6. whether a macro definition's every expansion agrees (§9.2);
7. what the user's policy pins.

Each is a **fact**, written per observer into a new shard section and
folded. The facts:

| Fact | Per observer | Fold | Size |
|---|---|---|---|
| ownership | the `made` and `fixed` lists of WP-150, as they are | WP-150 stage 3's join | exists |
| defined | keys of owned entities with external linkage that this unit **defines** | union | one key per definition |
| declared-only | keys of owned functions and variables with external linkage declared and not defined here | union, minus `defined` | small after the subtraction |
| capture | per owned file seen: the identifiers of §6.2's five sources that this unit would capture, each with its source; and `opcapture`, the operator names of R6b | union per file | proportional to real conflicts; empty for a fresh destination |
| collision | keys of movers whose post-image name is the name of an entity declared in the destination here (a dependency's or a resident) | union | small |
| existing | keys of residents: owned entities already under the destination (program-wide by key; local ones by key and file, WP-144's two classes) | union | residents only |
| directive | per owned using-directive under the rule: what is reached through it, whether the movers' view is declared before it, and the captured tokens after it with their files and tiers (U1) | per directive: `pair`, `retarget`, `none` or `unpaired` | one row per directive |
| alias | per owned namespace-alias declaration under the rule: does a use through it reach a staying entity, a moving one | "or" per alias | one row per alias |
| block | per owned namespace opening under the rule root that holds a stayer here: its file offset | union | one row per mixed block |
| macro | per owned macro definition: per body token that a rule would edit, the bytes wanted, per expansion; and whether any expansion wants none | agree or not, per token | one row per edited body token |
| uncovered | owned file ranges this unit did not parse: skipped groups, unsubstituted arguments, unexpanded bodies | intersection over observers | ranges |
| strings | owned string-literal tokens whose text contains `legacy::` or names the root | union | for the report only |

The **basis** is the fold, the policy and the rule, in canonical
bytes, named by `H("slip.migrate.basis.v1", ...)`. It holds:

- the **stay set**: entity keys with a reason each (§4);
- `capture(F)` for each owned file with a non-empty set;
- the alias decisions, the mixed blocks, the agreeing macro tokens;
- the pins of earlier rounds.

Its size is proportional to what is exceptional (stayers, conflicts,
mixed blocks), not to the code. A map job of round ≥ 1 loads it once
(a sorted table, memory-mapped), and every claim it writes is a
function of its own unit and the basis.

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
   of a wrap and for a paired directive; `keep` where a rule examined
   an owned site whose bytes another observer might want changed and
   decided it stands (so that disagreement shows as `divergent` and not
   as a silent majority); `refuse` with a reason and a **pin set**
   (§11.3);
3. **derived claims**: the same, for places in rebuilt files (§10),
   in a section of their own that reduce keeps apart;
4. **reports**: uncovered ranges, strings, notes.

A reference that needs no edit and could need none in any observer
(its target and its context are on the same side under B, and its
identifier is not in `capture(F)`) writes nothing. That is most
references: inside one root, most names keep working.

### 3.5 What reduce does

`spec/edits.md` §5, unchanged in kind: sites collapse by `(file, lo,
hi)`; unanimous `replace` is live; disagreement is `divergent`; a
`refuse` wins its site. Three additions, each a package:

- the fold and the `basis_stale` check (§3.3);
- insertion sites and their order (§5.4);
- **reading each distinct claim blob once** (§14.2): a header's claims
  are the same bytes in every observer that includes it in the same
  context, and are stored once.

Because every claim is definite, thousands of observers agreeing about
a shared header is the existing unanimity rule, and a disagreement is
a real one (two configurations seeing different code at one place). It
is reported at the site with both readings, as today.

## 4. What stays

A unit **stays** iff its entity is in the stay set of the basis.
Everything else that is owned under the rule root moves.

| | Stays | From |
|---|---|---|
| S1 | **A dependency entity in any observer.** The definition is `spec/verify.md` §2.1, used as it is: declared in a read-only file (per inclusion); named by a token spelled in a read-only macro body; an explicit or partial specialisation, or a deduction guide, of a dependency's template; an entity with C linkage declared in a rebuilt file. The fold of `fixed` makes it true in every observer once it is true in one. | ownership fact |
| S2 | **A function or variable with external linkage that owned code declares and no observer defines**, and that is not a builtin, deleted, defaulted or pure virtual. Its definition is in a binary Slip does not see, or nowhere. Moving it would change a symbol nobody rebuilds. (O4.) | declared-only fact |
| S3 | **The user's list.** | policy |
| S4 | **An owned function that ADL must keep finding through types that stay.** For an owned non-member function `f`, take the classes and enumerations under the rule root that ADL associates with its parameter types (as the language does: the type itself, through pointers, references and arrays, its template arguments, and for a specialisation of a **dependency's template** the template's own namespace, which stays). `f` stays iff that set has a stayer and **no mover**, and `f` is one of: an operator function or literal operator; a function named in the policy's `adl-hook` list (default `begin`, `end`, `get`, `swap`, `hash_value`, `to_string`, `size`, `data`: the names the language or the standard library look up with no written reference); or a function that some observer records a use of found by `Adl` alone, the per-specialisation rows of a dependency's templates included (R1). With a stayer and a mover in the set, either side finds it and it moves. With nothing under the rule root in the set (`operator<<(std::ostream &, int)`), it is found by ordinary lookup only: it moves, and a use from a context that stays is R6b's refusal. A **hidden friend** needs no rule: it stays or moves with its class. | computed in the fold from the stay set and the uses; iterated to a fixed point |
| S5 | **A mover that collides**: its post-image name is the name of an entity the destination already declares in some observer (a dependency's, or a resident), and it is not a function allowed by `allow-overload`, and it is not a namespace (namespaces merge). Reported as `collides`. WP-144 says a collision between an existing and a moved entity across observers is not verified, so the plan must not make one. | collision fact |
| S6 | **Pins** from refusals of earlier rounds (§11.3). | basis |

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
them: S2, S3, S4, S5, S6, and the S1 entities that some observer sees
only through owned declarations.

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
| M1 | **No stayer in `B` in any observer** (the block fact has no row): the root's name token is renamed. For `namespace legacy {` and for `namespace legacy::a::b {` that is the token `legacy`. An opening of a nested namespace written inside a renamed block (`namespace a {` inside `namespace legacy {`) needs no edit. | `replace` of the name token by `identifier("acme")` | the token is not tier 0 or agreed tier 2 (§9): `macro_body` or `crossing`, pin set = every mover in `B` |
| M2 | **Every unit in `B` is a stayer in every observer, and `B` has no uncovered range at member level:** nothing. | none | never |
| M3 | **Mixed:** M1's rename, and each **run** of stayers is wrapped. A run is a maximal sequence of stayers with nothing but white space and comments between them *in the file's bytes* (so every observer that sees one sees all of it). The wrap closes every namespace from the member's scope up to the root and reopens the stayers' view, then the reverse after the run. | two `insert` claims, one group, `indivisible` | below |
| M4 | A run that is the **first** thing after `B`'s opening brace: `B` keeps its name and only the trailing half is inserted (`} namespace acme {`). A run that is the **last** thing before the closing brace: only the leading half. A block that is one run: M2. So no empty block is written. | one `insert` | as M3 |
| M5 | **An out-of-line definition or redeclaration at another scope** (`void legacy::C::f() {}` at global scope; `struct legacy::C::Inner {};`): the qualifier of the declarator is a written reference and is respelled by R3. Nothing is wrapped. | by R3 | by R3 |
| M6 | **A using-directive, a using-declaration or a namespace alias that is itself a member of `B`** moves with the block as bytes, and its *target* is treated by U1–U3. It is never a stayer by itself. | by U1–U3 | by U1–U3 |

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

### 5.2 Why observers agree

- The stay set is the basis's, the same in every observer.
- A run is defined on the file's bytes, not on what a unit parsed.
- Whether a block is M1, M2 or M3 is the block fact, a fold: an
  observer that sees only movers in a block that another configuration
  sees a stayer in still renames the header, and the other observer
  writes the wrap. An observer that sees *only stayers* in a block the
  fold calls mixed writes the M3 claims for what it sees.
- M2's second condition exists for the same reason: a block with a
  skipped group at member level may hold a mover no observer parsed.
  It is then treated as mixed: renamed, with its visible stayers
  wrapped. (The skipped group is reported as uncovered either way.)

### 5.3 Refusals of a wrap

| Reason | When | Pin set |
|---|---|---|
| `macro_body` | the block's braces or header, or the member's first or last token, come from a macro body (`_LIBCPP_BEGIN_NAMESPACE_STD`), and the definition-level edit of §9.2 does not apply | the movers of the block (the block stays whole), or, for a member, see below |
| `crossing` | the member's extent is not a file range (it starts in one expansion and ends outside it) | the movers of the block |
| `mixed_expansion` | one macro invocation declares a stayer and a mover (`DEFINE_BOTH(Dep, Mine)`) | the movers it declares |
| `mixed_declaration` | one declaration with several declarators declares a stayer and a mover | the movers it declares |
| `conditional_split` | the two insertion points of a wrap are in different conditional groups, or a `#if`, `#else` or `#endif` lies between a run's members and the brace M4 would rely on | the movers of the block |
| `inline_reopening` | the block reopens an inline namespace without the keyword, and the first opening of that namespace in some observer is in a read-only file: the movers' view would not be inline | the movers of the block |
| `linkage_block` | the stayer is inside a `extern "C" { … }` block that also holds movers, inside the namespace | the movers in the linkage block |

A member that is **a whole macro invocation** (the declaration's first
and last tokens are the invocation's first and last file tokens) is
wrapped as a unit around the invocation: tier 1 is not needed, the
insertions are at tier 0 on either side. This is the common LLVM case
(`LLVM_YAML_IS_SEQUENCE_VECTOR(Mine)` inside a block).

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
- Ranks used by M4: 0 for a wrap's closing half at an offset, 1 for a
  reopening half, 2 for a paired directive. A trailing half of one run
  and the leading half of the next never share an offset (they would be
  one run).
- Apply writes insertions at an offset in `(side, rank)` order, `after`
  before `before`. White space: each insertion is written on a line of
  its own, with the indentation of the line of the token it binds to;
  apply adds the line breaks. 08's re-indentation package may refine
  this; the tokens are what is specified.
- The verifier needs nothing new for an insertion as such: the
  post-image is parsed and every entity is compared under the declared
  rules. An insertion has no spelled obligation unless a piece carries
  one.

This is package F1. It is the same format 08's `insert` (its package
E2b) lowers to; whichever lands first defines it, and 09 needs only
what is above.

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
  `spec/ast.md` §18.2, §18.12);
- its role (§18.3 and §18.13: `Operator` and `UdSuffix` included) and
  `how` (§18.7): `Unqualified`, `Qualified`, `Member`, `Adl`, `Both`,
  `Builtin`, `Injected`, and the using-directive it was found through,
  if any;
- for `Adl` and `Both`, the associated set: namespaces, classes and
  enumerations;
- `ctx(p)` and whether it moves; `home(E)`;
- `capture(F)` from the basis;
- the tier of `W`'s tokens (§9).

A use **needs an edit** when the rules below give bytes different from
those written.

### 6.2 The rules

| | Rule |
|---|---|
| R1 | **Read-only files are never edited.** A reference in one whose referent stays is skipped. A reference in one whose referent is a mover is `refuse(not_owned)` with pin set `{E}`: the dependency names something the run wanted to move. (For a per-inclusion read-only reading of an owned file the same holds.) "A dependency's code does not see what moves" is **false for its templates**: a dependency's template instantiated with an owned type looks up `hash_value(x)`, `begin(r)`, `operator<<` by ADL at instantiation. Those are per-specialisation rows (Kiln §18.9) and are examined by R6a (ii) and R6b (i); a split there cannot be edited and is `refuse(not_owned)` with the callee as pin set, which is the use-driven half of S4. |
| R2 | **Keep `W` when it provably still denotes `E`.** In every case below the **first identifier of `W` must not be in `capture(F)`** (review 2, MF4: `Y::X` written in moved code finds `acme::Y` if the destination has one). (a) `W` is qualified and every namespace component of its qualifier names, post-image, the namespace on `home(E)`'s path that it named before. (b) `W` is unqualified, `how` is `Unqualified` with no directive, and the scope it was found in is, post-image, still a scope of `ctx(p)`'s chain: `E` and `ctx(p)` are both movers, both stayers, or `E` is not under the rule root at all. (c) `W`, or the first component of its qualifier, was found through a using-directive `U`: `E` is, post-image, a member of a namespace that `U` or the directive U1 writes nominates from a scope that still applies. (d) `how` is `Member`, `Injected` or `Builtin` (for operators see R6b). |
| R3 | **A qualified name is respelled by its referent, not by its components.** If R2 fails, the qualifier becomes `home(E)`'s path: with as many leading components dropped as `W` had dropped **only where the first identifier that remains is not in `capture(F)` and names, post-image, the namespace it named** (MF9); in full from the root otherwise, under R10. A leading `::` is kept if written. This has an answer when a namespace has two views: `legacy::x::T` is `acme::x::T` iff `T` moves. A component that is a namespace alias is kept iff U3 says the alias, post-image, denotes the namespace on `home(E)`'s path; otherwise it is replaced by the path. A name whose scope is the global namespace or a class in it (`Y::X` captured) becomes `::Y::X`. |
| R4 | **Qualify what the move parted, and what is captured.** An unqualified `W` found by ordinary lookup, where R2 fails, is written as `home(E)`'s path from the root followed by the name: `legacy::StringRef` from moved code, `acme::Mine` from code that stays, `::log` for a global captured by the destination. Always from the root, never a relative form: the spelling does not depend on which views exist in a given observer. R10 applies to the root component. |
| R5 | **Capture.** `capture(F)` is the union, over **the observers that read `F`**, of five sources. (c1) *The new chain:* identifiers declared pre-image in the closure of any namespace that the rule gives some moving context in `F` as a new enclosing namespace: the destination **and every nested namespace a moved one merges with** (`acme::sub` for a context in `legacy::sub`: MF5), with inline children walked (MF12, `inline namespace __1`) and directives followed. (c2) *Associated namespaces:* the name of a call in `F` found by ADL, when it is declared, as anything, in the closure of the post-image namespace of an associated class or enumeration that moves. (c3) *Arrivals:* R11. (c4) *After a new directive:* U1. (c5) *Shadowed roots:* R10. **One exemption:** a declaration of `i` *as a namespace* `acme…::i` does not capture a component that named the namespace `legacy…::i` (the rule merges the two; without this every `detail::x` on both sides is qualified); the set records it as `merge-only`. Operator names are never in the set (R6b). The set is of identifiers, not entities: it over-qualifies and never under-qualifies. |
| R6a | **ADL, named functions** (`how` is `Adl` or `Both`). Kept iff all of: (i) post-image, `home(E)` is the namespace of at least one associated class or enumeration of the call (Kiln's recorded set), or `E` is found from `ctx(p)`'s chain in the `Both` case under R2(b); (ii) every associated class and enumeration under the rule root is on the same side as `E`; (iii) **the name is not in `capture(F)`**: by (c1) for the context's new chain (MF6: a dependency's `acme::f` that is an object or any non-function is found by ordinary lookup first and **turns ADL off, silently**), and by (c2) for the associated namespaces (new candidates). Otherwise it is qualified by R4, which fixes the callee; that is refused instead (`adl_only`, pin set `{E} ∪` the associated entities on the other side) when `E` is a hidden friend (no declaration at namespace scope, Kiln §23), which has no qualified name. |
| R6b | **Operators and literal operators** (roles `Operator`, `UdSuffix`). They **have** reference rows at the pin (Kiln §18.13) with `how` as `Member`, `Builtin`, `Adl` or `Unqualified`; they cannot be requalified, so the rule is *keep or refuse*. (i) **Split:** a non-member callee `E` must stay findable: kept iff `E` and `ctx(p)` are on the same side, or `E` is on the same side as an operand type's associated class or enumeration under the rule root; else `refuse(operator_split)`, pin set `{E}` if the operands stay, else the operand types' units. S4 is what makes this rare. (ii) **Capture, whatever the callee, built-in and member-less uses included** (MF7): if the context moves or an operand's associated class or enumeration moves, and the operator's name is in `opcapture(F)`, `refuse(operator_captured)`, pin set = the context and those operand units. `opcapture(F)` holds an operator name iff, in some observer of `F`, the closure of a new-chain namespace or of such an operand's post-image namespace declares that operator as a **function template one of whose parameters is a bare template parameter** (`E`, `const T &`, `T &&`): the shape that can beat a built-in or an exact match for a type it has never heard of. (iii) **Everything else is kept and proved by digest equality.** The identifier-level test of R5 is *not* applied to operators: any real destination declares `==` and `<<`, and the test would refuse every such use in moved code. A non-template operator in the destination can win only through a conversion to its parameter types, and deciding that is overload resolution; the holder's digest names the operator function chosen (or that it was built-in), so a change is a finding at the expression and an ambiguity is a post-image error there. Kiln does not yet record `Both` or the associated set for operators (its WP-2920): until then the associated set is computed from the operand types in the tree. |
| R6c | **Lookups with no token**: `begin`/`end` of a range-based `for`, `get` and `tuple_size` of a structured binding, the conversion function of an implicit conversion, `operator new`/`delete` chosen for a class, the customisation points of a coroutine, a defaulted comparison's calls. Kiln has no record (§16, KM2). The tree shows the construct and, for most, the function chosen. **Kept** when the chosen function is a member or builtin, or is on the same side as at least one associated class or enumeration of the operand types under the rule root and none is on the other side (these lookups are ADL-only: the context's chain does not matter); **`refuse(implicit_split)`** at the construct otherwise, pin set as R6b. When the tree does not show the chosen function, the test is made as if a non-member were chosen. Candidates that *arrive* in an associated namespace are R6b (iii): digest equality. S4's hook list keeps `begin`, `end` and `get` with operands that stay, so that the split is not found late, as a build error (review 2's `rangefor_begin`). |
| R7 | **Declarator qualifiers, elaborated specifiers, base specifiers, `friend` declarations, designators**: roles `Redecl`, `Elaborated`, `SpecTarget`, `Designator` are written references; R2–R5 apply. A friend declaration is U4. |
| R8 | **Tiers** (§9). A reference at tier 0, tier 1, or agreed tier 2 is edited. One at tier 2 without agreement, tier 3 or tier X that needs an edit is `refuse(macro_body)` (or the tier's reason), reported per macro. One that needs no edit under R2 is silent. |
| R9 | **Dependent names** (no single referent). The found set at the definition (§18.12) stands for `E`: if every member of it is on one side and (b) fails, R4 qualifies with that side's path; if the set is split or empty (a name found only at instantiation), `refuse(dependent_split)`. A dependent call with an ADL row in any recorded instantiation (§18.9) whose callee is not in the definition's found set is `refuse(dependent_adl)`: qualifying would lose it. The edit is proved by G-dep (§12.3); until G-dep lands every dependent name that needs an edit is `refuse(dependent)`. Pin set: `ctx(p)`'s unit when the found set stays for a reason other than a pin, else the found set. |
| R10 | **The root that Slip writes is itself a first identifier.** `legacy` or `acme` at the head of a path written by R3 or R4 gets a leading `::` iff it is in `capture(F)`: by (c1) to (c4), or by (c5): some observer of `F` declares that identifier in a scope, other than the global namespace, that encloses a place in `F` (`namespace other { namespace acme { … } }`, a class member named `legacy`). The decision is per file, so every observer writes the same bytes. |
| R11 | **Arrivals.** An unqualified or first-identifier `W` in a context that does not move and whose chain already contains the destination (a resident, a dependency's code in `acme`, code after an existing `using namespace acme;`), found outside the destination, whose identifier is the identifier of a mover that some observer of `F` declares before it: the identifier is in `capture(F)` (c3) and R3 or R4 respells it to what it denoted. In a read-only file that is `refuse(not_owned)`, pin set = the movers of that identifier. Functions that arrive as **ADL candidates** for calls already associated with the destination are R6a (iii) in owned files; in read-only files, and for operators, they are not predicted (X5): the verifier reports a changed callee at the call, and the repair is a pin or `stay`. The survey lists the arriving function names that are ADL call names in the destination, as a watch list. |
| R12 | **Never a fragment of a name.** A claim covers the whole written name (qualifier and identifier, Kiln's `qual` and name extents) as one `spelled(K, text)` piece with `E`'s key. A name whose qualifier and identifier are at different tiers is refused (`crossing`). |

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

For a non-dependent call found by ordinary lookup, `home(E)::f` finds
the declarations of `f` in `E`'s namespace visible at `p`: a subset of
what unqualified lookup plus ADL offered, containing `E`. `E` was the
best viable function of the larger set, so it is of the smaller. For a
call found by ADL alone the same holds unless `E` is a hidden friend
(R6a refuses). For a dependent call the argument fails (later
declarations are found at instantiation by ADL only), which is why R9
is separate. None of this is relied on: the digest of the calling
entity names the callee.

## 7. Directives, using-declarations, aliases, friends

| | Rule | Refused when |
|---|---|---|
| U1 | **An owned using-directive at `q` in `F` nominating a namespace `N` under the rule root.** *Reached*: the entities found through it in any observer, by unqualified lookup or by a qualified name whose scope holds the directive (`::x`, `M::x`). If none of them moves: **no edit**. If some move, a directive for the movers' view is wanted: `using namespace <rule(N)>;` **paired** after the old one (`insert`, rank 2, a `spelled` piece keyed by the namespace), or the old one **retargeted** (`replace`) when no reached entity stays and no observer of `F` declares a stayer's view of `N` before `q` (the old root might not be declared there any more). The new directive is written only if the directive fact folds to *safe*: in **every** observer of `F`, (i) the movers' view of `N` is declared before `q` post-image, and (ii) **every identifier token after `q` in the translation unit, qualified or not, in whatever file** (MF8: a directive is seen by later blocks of its namespace and by every qualified name into it), whose identifier is declared in the closure of `rule(N)`, is one of: a declaring name or a member name after `.` or `->`; a reference found in a scope nested inside the directive's scope; a reference whose referent is post-image a member of that closure; or **a reference in `F` itself that R3 or R4 can respell**. The last kind joins `capture(F)` (c4) and is respelled. A token test, never a lookup; a dependent name counts by its token. | Not a refusal of the run: when the fact is not *safe* (`unpaired`: a captured token in another file or a read-only one, at a tier that cannot be edited, or the destination not declared before `q`), **no directive is written and every reached mover's use is qualified by R4**, which is always right. An operator or literal operator reached only through the directive is then `operator_split`. Reported as a note per directive. |
| U2 | **An owned using-declaration `using legacy::x;`.** Respelled by R3 when everything it names moves; kept when everything stays; when it names functions on both sides, replaced by two using-declarations (one `replace` of the whole declaration: a `copy` of the original and a second with the other path). A using-declaration at class scope (`using Base::f;`) is R3 on its qualifier. A name found *through* a using-declaration is kept when the using-declaration and `ctx(p)` are on the same side, and is otherwise R4 to the underlying entity. | `mixed_using` when Kiln's row does not give the full named set (an unresolved using in a template): refuse, pin set = the movers of that name. |
| U3 | **An owned namespace alias `namespace L = legacy::x;`.** From the alias fact: reached entities all move → the target is respelled by R3 (`acme::x`); all stay → kept; both → the alias is kept, and each use through it whose referent moves is respelled in full by R3 (the alias component is replaced by the path). An alias no observer uses follows the namespace: retargeted iff the namespace has no stayer's view in any observer of `F`. | never; the mixed case is a note per alias. |
| U4 | **Friend declarations.** `friend class legacy::X;` and `friend void legacy::f(T);` are qualified names: R3. An **unqualified** friend declaration that **redeclares** an entity declared elsewhere (Kiln §23 gives the written form and whether it is the first declaration) names the entity through the innermost enclosing namespace: if the class and the befriended entity end on different sides, it is respelled with a qualifier (`friend class legacy::X;`), which is well-formed because the entity has an earlier declaration. A friend that is the entity's **only** declaration (a hidden friend) moves or stays with its class and needs nothing. | `friend_first_declaration`: an unqualified friend function declaration that is the *first* declaration in this observer but not in another, with the two sides different. Pin set: the class's unit. |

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
| strings and comments | never edited. Strings spelling the root are listed (§11.1); `__PRETTY_FUNCTION__`-derived strings are notes (WP-112) | LLVM's pass names are derived from type names: §13.5 |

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
   R-rules give at the body tokens (`replace`, or `keep` when the rules
   want the bytes as they are).
2. The macro fact folds them: a body token is **agreed** iff every
   expansion in every observer wrote the same claim. The basis lists
   the agreed tokens; round 1's claims at them are then unanimous by
   construction, and the edit goes through reduce as a tier 0 edit of
   the definition's line.
3. A token that is not agreed: every expansion that wanted an edit is
   `refuse(macro_body)` with the definition as the report's group, the
   two readings, and the count of expansions on each side.
4. **A definition no observer expands** is not edited and is reported
   as uncovered. A definition expanded in a read-only file with a
   moved referent is R1's refusal.
5. R12 holds across the boundary: a name whose qualifier is in the body
   and whose identifier is an argument is `crossing`.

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
| `#define BEGIN_NS namespace legacy {` in an owned file | the body token `legacy` is a block name per expansion: M1 at the definition iff every expansion's block is all movers (agreed). If some expansion's block holds a stayer: `macro_body`, the blocks of that macro stay whole (pin set: their movers), reported once for the macro. |
| the same in a read-only file | every member of such a block is a dependency entity by S1 (its namespace's name token is not the member's name token, so this is **not** automatic): the block cannot be renamed, so its movers are pinned with reason `macro_body`. The libc++ case. |
| `#define QUAL(x) legacy::x` in an owned file | tier 2 references; agreed iff every expansion's referent ends on the same side. |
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
reported by file range. **Within them the report lists every token
that is the rule root's identifier** (`legacy`, by raw token): bytes
that name the old root and that no edit could reach, which is what a
release-only run leaves inside `assert` (review 2). They are closed by adding a configuration (a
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
| stay set | counts by reason S1–S5, and the list for S2, S4 and S5 |
| declared, never defined | S2's functions and variables; classes declared and never defined in the plan (information) |
| collisions | S5, with both declarations |
| macro audit | per owned macro whose body a rule would edit: agreed or not, with expansion counts; per read-only macro whose body names a mover |
| generated | each rebuilt file's kind (§10) |
| uncovered | byte ranges no observer parsed, by cause, with totals per directory |
| strings | owned string literals spelling the root (for a person) |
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

### 11.3 Repair

A refused site leaves the run in one of two states, by `--on-refusal`:

- **`report`**: no edit set is applied. The report's groups are the
  work list. The user repairs and runs again; survey shards are reused,
  so a second run costs the plan round only.
- **`pin`**: each refusal's pin set joins the basis as S6 and the next
  round plans with those units staying. Pins are monotone (a round
  only adds), so the rounds reach a fixed point; the run stops with an
  error if pins pass `--max-pins` (default 2% of movers): a cascade
  means a cause that a person should fix at its root.

**The pin set** of a refusal is the smallest set of units whose staying
makes the site need no edit under R2: for a qualified `legacy::E` that
cannot be respelled, `{E}`; for an unqualified name found in `legacy`
from a moving context, `{E, ctx(p)}`; where `E` already stays, the
context alone. It is computed by the rule that refused.

How each kind of refusal is repaired:

| Refusal | By hand | By the tool |
|---|---|---|
| `macro_body`, not agreed | change the macro so its expansions agree (take the name as a parameter), or qualify inside the body | re-run: the token is then tier 1 or agreed |
| `macro_body`, read-only macro | nothing to edit; decide what stays | `stay` in the policy, or `pin` |
| `not_owned` | widen `--owned`, or accept that the entity stays | `stay`, or `pin` |
| `operator_split`, `implicit_split`, `adl_only` | move or keep the operator with its operands; or write the call explicitly | `stay` for the function; S4 usually prevents it |
| `dependent*` | qualify by hand, then re-run: the name is then qualified and R3 applies | after G-dep, none needed for the unsplit case |
| `conditional_split`, `crossing`, `mixed_*` | split the declaration or move the `#if` | re-run |
| `divergent` | the two configurations see different code at one place; edit so they agree | re-run |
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
| `kept` | §4: the stay set minus the entities that are a dependency's in every observer that declares them |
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
| **G-dep** | **A qualifier added to a dependent name.** WP-154 covers a dependent token *respelled for a rename*; a spelled obligation answered by an unresolved name fails. `cast<T>(v)`, `make_range(a, b)`, `handleErrors(...)` with dependent arguments in owned templates must become `llvm::cast<T>(v)`. | Package V2 (trusted base, design first): a `Declared.tokens` entry "qualified by namespace `N`", accepted when (i) the post-image qualifier is non-dependent and denotes `N` under the rules, (ii) the pre-image found set at the definition equals the post-image found set under the rules, (iii) every recorded instantiation's digest is equal (already compared), with WP-154's witness rule for a pattern no observer instantiates. |
| **G-str** | **An edited argument that is also stringised.** gtest's `EXPECT_EQ(a, b)` and, with assertions on, `assert(e)` substitute the argument *and* make a string of it. Requalifying inside changes the string, so the holder's digest differs. | Package V3 (trusted base, design first): a string literal that Kiln marks `Made{Stringize}` is digested with the argument's tokens inside applied edit ranges replaced by a marker, pre- and post-image alike; each such string is a note in the report, and a finding under `--strict-strings`. Precedent: WP-112. Without it, unit tests and every assertion build fail to verify. |
| G-kept | The `kept` list at scale, written from the basis and checked against `spec/verify.md` §9.2's `direct` and `kept_via`. | Package V1. |
| G-op | `slip_kiln::written` leaves out the `Operator` and `UdSuffix` roles (a WP-163 note). R6b reads them. Not trusted base: the digest already has every callee. | Package R3a. |
| G-ins | Insertions in the edits format, reduce, apply, and the overlay. | Package F1. |
| G-gen | Derived edits and the generated check. | Package G1, on WP-165. |
| G-hole | The three ownership holes of `spec/verify.md` §9.2 remain. S2 and the survey's lists narrow the first; the guard-skipped inclusion needs Kiln's skipped-inclusion record (§16, KM4). | stated limit; KM4 |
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

Rung 1's unit-test observer needs G-str; until V3 lands, rung 1 runs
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

- Where: `/build/slip-helper/m4/` (the build volume; 750 GB free).
  Never the workspace mount, never `/tmp`.
- Source: the post-image written by `slip migrate apply --tree`, with
  the companion patches (§13.5) applied on top as a recorded patch
  series.
- Configure: as the corpus (`bench/corpora.toml`: clang-19, C++17,
  Release, targets X86 and AArch64, tests on), with
  `LLVM_ENABLE_PROJECTS` empty, `LLVM_PARALLEL_LINK_JOBS=2`,
  `LLVM_PARALLEL_COMPILE_JOBS=8`.
- Run: `ninja -j 8` under the jobserver of `scripts/env.sh`; then
  `ninja check-llvm` with `LIT_OPTS=-j8`. Both in the background, with
  the log in the workspace's `.build/`.
- Compare: the post-image's failing set with the baseline's. The exit
  criterion is *no test fails that passed before*.
- Memory: a Release link of an LLVM tool peaks near 1 GB; eight
  compiles plus two links stay under 12 GB of the 16 GB cgroup. No
  Slip job runs during the build.
- Cost: about 2 h per build and 0.5 h per test run at `-j 8`; two
  builds (baseline, post) and two test runs: about 5 h, 15 to 25 GB
  per build tree.

Harness: `cargo xtask corpus migrate --rung N [--build] [--accept …]`,
on the pattern of `corpus rename`.

### 13.4 Budgets

Demo 2's record, for comparison (LLVM with clang, 4,061 observers):
map 13,098 CPU-s at `-j 4` (3.2 s per observer; peak RSS 834 MB);
verify 59,708 CPU-s (14.7 s per observer; peak 1.64 GB); reduce 1.1 s
for 7,964 claims; the `-j 8` run mapped all 4,061 observers in 2,763 s
(5.4 worker-seconds per observer) and reduced in 12.5 s. (The brief's
"46.6 min" is that whole run, not `lib/Support` alone.)

Rung 3, about 2,400 observers at `-j 8`:

| Stage | Budget per observer | Wall | Peak RSS per job | STOP if |
|---|---|---|---|---|
| survey | 5.5 worker-s | 28 min | 1.0 GB | over 45 min |
| plan round | 7.5 worker-s | 38 min | 1.2 GB | over 60 min, or 1.5 GB |
| reduce | – | 15 min, 4 GB | – | over 30 min or 6 GB |
| apply | – | 5 min | – | over 15 min |
| verify | 20 worker-s | 100 min | 2.2 GB | over 150 min, or 3 GB |
| **Slip, one pass** | | **about 3.1 h** | | **over 5 h** |
| each pin round | re-maps the affected observers only | under 40 min | | more than 3 rounds |
| build and test, twice | | about 5 h | | |

Expected volumes on rung 3 (to be measured at rung 1 and corrected):
10⁸ claims before collapse, 10⁶ to 10⁷ live sites, a basis under
50 MB. The harness records wall time and peak RSS per stage as it does
for `corpus rename`, and a run past a STOP line is a defect, not a
slow day.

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
| (file, include context) | the claims and facts of an owned file's inclusion, **stored once** | the number of distinct contexts of a header is small (usually 1 to 3) |
| owned file | `capture(F)`; the uncovered intersection | proportional to conflicts |
| entity | one stay-set row if it stays; nothing if it moves | stayers only |
| macro definition | one row per body token that wants an edit | |
| run | one basis; one edit set; one derived edit set; one report | |

### 14.2 Claim blobs

A widely included header yields the same claims in every observer that
enters it in the same state. Stored per observer, rung 3 writes 10⁸
claims of which 10⁶ are distinct, and the real codebase a hundred
times that. So a map job writes the claims of each **(file, include
context)** as a content-addressed blob, and its shard lists the blobs
by name, as WP-172 does for owned lists. The include context is the
digest of what can make the file's claims differ: the macro state at
entry that the file reads, and the basis. Reduce reads each distinct
blob once and counts votes by multiplicity. A map job that finds the
blob already in the store does not write it again; it still has to
compute it (a later package can skip that with a cache keyed by the
context).

### 14.3 What must never be quadratic

| Never | Instead |
|---|---|
| observers × sites held in reduce | blobs by multiplicity; sorted merge; `spec/edits.md` §5.6's O(C log C) on distinct claims |
| a destination identifier set per observer, or over every observer | the capture fact: only intersections, per file |
| a pin round that re-maps everything | each shard records the basis entries it consulted (a sorted list of entry digests); a round re-maps the observers whose list meets the changed entries |
| the stay set consulted by scanning | a sorted table, binary search per reference; S4's fixed point runs on stayers' signatures only |
| one `kept` or `existing` list per observer | WP-172's per-file lists |
| the uncovered report as observers × ranges | intersection folded in file order |
| per-reference work in the fold | facts are per entity, per file or per macro; references appear only in claims |

Per-observer cost is the parse; nothing in the plan grows with the
number of *other* observers. The fold and reduce are sort-merge over
distinct blobs and parallelise by file.

## 15. What 08 must take

By the coordinator's ruling, 09 owns the requalification specification
and 08's §6 becomes a pointer to §4, §6 and §7 here; 08 keeps its API
surface (`spell`, `requalify`, `reopen`, `insert_using_directive`,
`expect_relocated`, `expect_kept`, `expect_existing`, `namespace_in`)
and its mechanism. Review 2 of 08 revision 2
(`.build/design-api-v1/review2-findings.md`; each shape compiled under
clang in `review2/*.cpp`) routed its rule defects here. Every one is
fixed in the rules above; the table says where, and each shape is a
fixture of H1.

### 15.1 Review 2's findings

| Finding | Shape | Fixed by |
|---|---|---|
| MF4 | `r2a_qualifier_first`, `inline_ns2`: a kept `Y::X` finds `acme::Y`; `S::v` finds `acme::__1::S` | R2: the **first identifier** of every kept name, qualified or not, is tested against `capture(F)`; R3 then writes `::Y::X` |
| MF5 | `r5_nested_merge`: `log(1.5)` in `legacy::sub` binds to the dependency's `acme::sub::log(int)` | R5 (c1): every namespace on the new chain that exists pre-image, nested merges included |
| MF6 | `r6a_adl_suppressed`: a dependency's object `acme::f` turns ADL off | R6a (iii): the call's name against (c1) for the context's chain, and (c2) for the associated namespaces; captured means qualified |
| MF7 | `r6b_builtin_enum`: `acme::operator\|` template beats the built-in for a moved enum | R6b (ii): `opcapture`, applied to built-in callees too |
| MF7, second part | identifier-level R5 on operators refuses every `==` and `<<` | R6b (iii): **stated choice**: only the greedy-template shape is refused; every other arrival is kept and proved by digest equality, because the alternative is either refusing everything or doing overload resolution in the plan. R6c likewise |
| MF8 | `udir_qualified`, `udir_in_namespace`: an inserted directive changes `::Foo`, later blocks of `M`, and `M::Foo` | U1 (ii): every identifier token after the directive in the translation unit, qualified ones included, in every file; a captured token outside the directive's own file means no directive |
| MF9 | `r3_components`: `acme::X` finds `other::acme::X` | R3 (components dropped only where the remaining first identifier is free) and R10 with (c5) |
| MF10 | WP-144 | residents (§2); the existing fact; `existing` and `existing_local` in §12.1; mapped = owned && !existing; S5 for the cross-observer collision; the census with the lists for the probe-abort rule. 08's `expect_existing` writes the same lists, and `relocate_namespace` contributes them from the fact; 08's R1a STOP on this is resolved |
| MF12 | inline children | the closure of §2, used by (c1), (c2), (c4) |
| should-fix, `stays()` | `rangefor_begin`; dependency templates; hidden friends; operators with no old-root parameter; pointer and template-argument types | S4 as rewritten (associated set by the language's rule; hook names; uses found by ADL alone; the three outcomes), R1's template clause, R6c |
| should-fix, macros | stringised argument; old-root tokens under `NDEBUG` | §9.1 tier 1 (`pasted` until G-str); §9.4's token list |

### 15.2 Other changes against 08 revision 2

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

1. **`reopen`** (08 §4.9) lowers to §5.1's form: runs defined on the
   file's bytes; M4's first and last cases; headers repeated by copy;
   the insertion format of §5.4 with its `side` and `rank` values. The
   equality test compares edit sets byte for byte.
2. **`insert_using_directive`** produces U1's result. 08's guard
   ("captures nothing") becomes U1's *safe*: captured references in the
   directive's own file are respelled and do not block the directive;
   anything captured elsewhere does.
3. **Decision lists** are 08's mechanism (X1 rejects them for the
   native path only). Resolved, they must equal the definite claims
   under the basis. The basis's facts are the natural source of 08's
   guards: 08's fact packages and F2 here should share one shard
   section.
4. **`expect_kept`** produces §12.1's `kept`, including the S1 entities
   that only another observer shows to be a dependency's.
   **`expect_existing`** produces its `existing` lists.
5. **G-str** and **G-dep** are trusted-base changes that 08's
   `requalify` depends on as much as the native path.
6. 08 §6.6's table of refusal drivers gains `not_owned` (closure),
   `operator_captured`, `conditional_split`, `inline_reopening` and
   generated uses, and loses "an operator … until KR12" as a large
   cause.

## 16. Requests to Kiln (drafts)

For the coordinator to send, in the form of [05](05-kiln-interface.md)
§3. Each stands alone; "today" is Kiln at `040bc36bf`. M4 **waits for
none of them**: each has an interim that refuses or over-qualifies.

| Id | Request | Today | Size |
|---|---|---|---|
| KM1 | **Operator entries: `both` and the ADL associated set.** For a written-reference entry of role `Operator` or `UdSuffix` (`spec/ast.md` §18.13): record `how` as `both` when ordinary lookup and ADL each found the chosen function, and record the associated set (`adl_set`: namespaces, classes, enumerations) exactly as §18.7 does for a named call, including for rewritten comparison candidates and the reversed form. This is Kiln's own backlog item WP-2920; the request is to schedule it. Slip uses it to decide whether an operator use survives when its operands' namespaces part: without it Slip derives the operand classes from the tree and misses associated namespaces that come from template arguments. | Entries exist with `how` = `member`, `adl` or `unqualified`; no `both`; `adl_set` is empty for operators. | S–M |
| KM2 | **Records for lookups that have no token.** A table, keyed by the node that caused the lookup, with the fields of a written-reference entry (chosen function, `how`, the directive it was found through, the associated set) for: `begin` and `end` of a range-based `for`; `get`, `tuple_size` and `tuple_element` of a structured binding; the conversion function or converting constructor of an implicit conversion; `operator new` and `operator delete` chosen for a `new` or `delete` expression where no token names them; `operator co_await`, `await_transform`, and the promise type's lookups of a coroutine; the calls in a defaulted comparison's body. A lookup that found a member or a builtin still gets its row (so that absence means "not recorded", never "member"). | The tree shows the construct and, for most, the function chosen; nothing records how it was found or what was associated. §18.13 lists these as not recorded. | M |
| KM3 | **Using-declarations and directives: what was found through what.** (a) For an entry of role `UsingDecl`: every declaration the using-declaration introduces (it can name several overloads), and, in a template where it is unresolved, an explicit mark. (b) For a reference found *through* a using-declaration: which one. (c) For a **qualified** name whose lookup followed a using-directive of the named namespace (`::x`, `M::x` found through `using namespace N;` in the global namespace or in `M`): the directive, as §18.7 gives it for unqualified names. | To be confirmed by the Kiln agent: §18.3 gives the role and a referent, and §18.7 the directive for an unqualified name; Slip found no statement for (a), (b) or (c). | S–M |
| KM4 | **Skipped inclusions.** In the preprocessing record's inclusion table, a row for an `#include` whose file was **not entered** because of an include guard or `#pragma once`, with the file's identity. Slip's ownership walk (`spec/verify.md` §9.2, the guard-skipped hole) needs to know that a read-only file *would have* declared something at this point of an owned chain. | Inclusions that enter a file are recorded; a skipped one leaves no row. | S |
| KM5 | **Not requested, for planning: lookup at a point.** "What would unqualified name `i` find at place `p`" for a finished unit. It would let R5 and R11 qualify less (identifier sets become exact). M4 does not need it. | – | L |

Also to report with the batch, as a documentation defect and not a
request: nothing. (The `ParentMap` item is 08's.)

Order of need: KM1 (removes R6b's remaining interim), KM3 (removes
`mixed_using`), KM2 (removes `implicit_split` over-refusals), KM4.

## 17. The package plan

Sizes: S under 400 lines changed, M 400 to 1,200, L beyond. **TB** =
trusted base (independent review before merge, mutation run required).
Every package runs the full `cargo xtask ci` on its branch with `main`
merged in, and stops for a ruling rather than widen its scope. Cost
guides are for the package's own tests unless a rung is named. The
coordinator assigns WP numbers; the ids here are for this plan.

The native transform lives in `crates/slip_refactor/src/relocate/`,
beside `rename/`, and shares its modules for references, families and
subjects where they fit.

### 17.1 Wave 1 (nothing needed; six in parallel)

**F1. Insertion claims** (M; **critical path**; shared with 08)
- Does: §5.4 in `spec/edits.md` (format, reader guards, reduce order,
  apply, overlay), `slip check`.
- Needs: nothing.
- Tests: `insert-before-after-order`, `insert-rank-order`,
  `insert-unanimous`, `insert-divergent`, `insert-inside-replaced-contested`,
  `insert-travels-with-copy`, `insert-at-directive-refused`,
  `insert-indent-own-line`, format guard rows for each new field.
- Mutations: rank ignored in apply; `after` written after `before`; an
  insertion inside a replaced range kept; an insertion not carried by a
  copy of its neighbour.
- STOP: any need to change what a `replace` site key is; any overlay
  version question beyond adding a kind.
- Cost: reduce and apply counters unchanged on `corpus rename` (no
  insertions there): within 2% of the recorded figures.

**F2. Facts sections, the fold, the basis** (M; **critical path**)
- Does: §3.3: the shard section, the fold (as a reduce mode), the
  basis format and its digest, `basis_stale`, the consulted-entries
  list of §14.3.
- Needs: nothing (the ownership fact reads WP-150's lists as they are
  on `main`; stage 3's join replaces the local fold when it lands).
- Tests: `fold-ownership-two-observers`, `fold-declared-only`,
  `fold-capture-per-file`, `fold-alias-or`, `fold-block-mixed`,
  `fold-macro-agree`, `fold-macro-disagree`, `fold-uncovered-intersection`,
  `basis-digest-stable-under-observer-order`, `basis-stale-detected`,
  S4's fixed point on a three-step chain.
- Mutations: fold order-dependent; `basis_stale` not raised when one
  fact changes; S4 applied once and not to a fixed point; capture
  unioned over all files.
- STOP: a fact that needs the transform's decisions to compute (it is
  then not a fact; return it).
- Cost: fold of 2,400 synthetic shards under 60 s and 2 GB.

**R3a. Operator and literal-operator roles in `slip_kiln::written`**
(S)
- Does: G-op: stop filtering `Operator` and `UdSuffix`; expose `how`,
  the directive and the associated set for every role.
- Needs: nothing.
- Tests: one per §18.13 form (binary, unary, call, subscript, arrow,
  rewritten comparison, literal operator, `new`, `co_await`); rename's
  existing suites unchanged.
- Mutations: a role dropped; a member operator reported as ADL.
- STOP: any Kiln row that contradicts §18.13 (a Kiln defect: report
  it, do not adapt).
- Cost: written-reference table build within 5% on `lib/Support`.

**H1. The fixture family and the pitfall rows** (M)
- Does: `tests/transform/migrate/<case>/` with pre-image, policy,
  expected edit set or expected refusal, and expected verify verdict,
  **written from this document before the transform exists**: one
  fixture per rule and per refusal of §4 to §9 (about 90), and 03 §7's
  hazards 1 to 16 as migrations.
- Needs: nothing (expected outputs are hand-written; each is checked
  with `clang++-19 -fsyntax-only` on pre- and post-image).
- Tests: the fixtures are the tests; a runner that skips cases whose
  package has not landed and fails on an unexpected pass.
- Mutations: n/a (the family is the oracle of the other packages).
- STOP: a case where this document does not determine the output:
  return it as a question, do not choose.
- Cost: the family under 3 min once everything lands.

**V2-design. Dependent qualification** (S, design seat; **TB design**;
**critical path**)
- Does: G-dep's specification as an addition to
  `spec/landed/edits/WP-154.md` and `spec/verify.md` §10: the entry
  form, the three conditions, the witness rule, the fail-closed cases.
- Needs: WP-154's merged design.
- STOP: if condition (ii) needs a Kiln fact §18.12 does not give.

**V3-design. Stringised arguments** (S, design seat; **TB design**;
**critical path**)
- Does: G-str's specification in `spec/digest.md` and `spec/verify.md`:
  what is hashed, the note, `--strict-strings`, the interaction with
  WP-112 and with an argument stringised but never substituted.
- Needs: nothing.
- STOP: if the marker rule could hide a string change outside an
  applied edit range.

### 17.2 Wave 2 (needs F1, F2)

**S0. The survey** (M; **early value for the real migration**)
- Does: round 0 and §11.1: the map job's facts for every row of §3.3,
  the report, the closure section, the macro audit, the strings list;
  `slip migrate survey`.
- Needs: F2; R3a for the ADL watch list.
- Tests: one fixture per report section; `survey-policy-entry-names-nothing`;
  `survey-closure-readonly-user`; rung 1 survey as a corpus test.
- Mutations: a read-only user of a mover not reported; an S2 entity
  that some observer defines listed; an uncovered range reported
  though one observer parsed it.
- STOP: facts section over 2 MB for any rung 1 observer.
- Cost: within 10% of the census parse; rung 3 survey under 28 min.

**M1. Moving declarations** (L; **critical path**)
- Does: §5: M1 to M6, the wraps, the refusals of §5.3, the block and
  macro-invocation members, the pin sets.
- Needs: F1, F2.
- Tests: H1's `move-*` (about 30): `move-block-renamed`,
  `move-nested-form`, `move-stayer-middle`, `move-stayer-first-no-empty-block`,
  `move-stayer-last`, `move-run-of-two`, `move-run-broken-by-if`,
  `move-all-stayers-untouched`, `move-all-stayers-with-skipped-group`,
  `move-nested-chain-wrap`, `move-attribute-repeated`,
  `move-inline-repeated`, `move-inline-reopening-refused`,
  `move-member-with-ifndef-ok`, `move-macro-invocation-member`,
  `move-mixed-expansion-refused`, `move-out-of-line-qualifier`,
  `move-braces-from-macro-refused`, `move-unnamed-inside`,
  `move-extern-c-inside`, `move-two-observers-agree`; each ending in
  `slip verify`.
- Mutations: a stayer's bytes moved; the header of a mixed block left
  unrenamed; a run spanning a directive; the reopened header without
  its attribute; an empty block written; a wrap half without its
  group.
- STOP: any shape where two observers under one basis would write
  different claims for the same bytes.
- Cost: map within 15% of rename's on `lib/Support`.

**R1. Written names: R1 to R5, R7, R10 to R12** (L; **critical path**)
- Does: §6 for non-dependent, non-ADL names; the capture fact's use;
  the spelled pieces; pin sets.
- Needs: F2; R3a.
- Tests: H1's `requalify-*` (about 35), named after the rule and case:
  `…-r2a-kept`, `…-r2b-both-move`, `…-r2c-directive`, `…-r3-two-views`,
  `…-r3-leading-colons-kept`, `…-r3-alias-component`,
  `…-r4-target-stays`, `…-r4-context-stays`, `…-r4-template-id-cxx17`,
  `…-r5-captured`, `…-r5-captured-in-other-observer-of-file`,
  `…-r5-not-captured-by-unrelated-observer`, `…-r5-namespace-merge-exempt`,
  `…-r5-inline-namespace`, `…-r5-directive-in-destination`,
  `…-r10-root-shadowed`, `…-r11-arrival-owned`, `…-r11-arrival-readonly-refused`,
  `…-r1-readonly-user-refused`, `…-r12-crossing`; review 2's shapes
  as fixtures with their `static_assert`s: `r2a_qualifier_first`,
  `inline_ns2`, `r5_nested_merge`, `r3_components`; pipeline cases
  `two-view`, `dependency-keeps-old-root`, `new-root-already-used`.
- Mutations: R5 from this unit only; R5 over all observers; the
  namespace exception applied to a class; a relative spelling; a
  missing `::` under R10; a read-only reference edited; a reference
  skipped silently in a read-only file though its referent moves.
- STOP: a rule that would have to guess what lookup does.
- Cost: under 1 s per unit for 300,000 references.

**V1. The declared lists from the basis** (M; **TB review** of what
feeds `Declared`)
- Does: §12.1: `slip migrate` writes `rules`, `files`, `kept`,
  `existing`; G-kept.
- Needs: F2; WP-144 2b.
- Tests: `kept-s2`, `kept-s4`, `kept-pin`, `kept-dependency-in-other-observer`,
  `kept-not-listed-when-dependency-everywhere`, `stale-when-kept-missing`,
  `existing-program-wide`, `existing-local-by-file`,
  `resident-collides-with-mover-pinned`.
- Mutations: a `kept` entry for a mover; an S1 entity seen as owned in
  one observer left out.
- STOP: any disagreement with `spec/verify.md` §9.2's `direct` and
  `kept_via`.

**V2. Dependent qualification** (M; **TB**; **critical path**)
- Does: V2-design.
- Needs: V2-design reviewed; WP-154's stages on `main`.
- Tests and mutations: from the design; at least: qualifier denotes
  another namespace; found sets differ; an instantiation's callee
  changes; an unwitnessed pattern.

**V3. Stringised arguments** (M; **TB**; **critical path** for rung 3)
- Does: V3-design.
- Needs: V3-design reviewed.
- Tests and mutations: from the design; at least: a string change
  outside an edit range is a finding; the note is counted; strict mode.

### 17.3 Wave 3 (needs M1, R1)

**C1. `slip migrate`: rounds, policy, store** (M; **critical path**)
- Does: §3.1, §3.2: the command, its subcommands, the policy file,
  rounds in the store, `--on-refusal`, pin rounds re-mapping by
  consulted entries.
- Needs: F2, S0, M1, R1.
- Tests: `migrate-end-to-end-small`, `migrate-policy-stay`,
  `migrate-policy-moves-overrides-s2`, `migrate-report-stops`,
  `migrate-pin-fixed-point`, `migrate-max-pins`, `migrate-resurvey-not-needed-on-policy-change`,
  `migrate-basis-stale-on-source-change`.
- Mutations: a pin dropped between rounds; a round reusing shards of
  another basis; exit status 0 with refusals under `report`.
- STOP: any change to `spec/edits.md` §10's protocol beyond new
  commands.

**R2. ADL, operators, implicit lookups** (M; **critical path**)
- Does: R6a, R6b, R6c; S4's inputs.
- Needs: R1, R3a.
- Tests: `adl-same-side-kept`, `adl-callee-moves-arg-stays-qualified`,
  `adl-hidden-friend-refused`, `adl-both-kept-by-context`,
  `operator-member-kept`, `operator-s4-stays-kept`, `operator-split-refused`,
  `operator-rewritten-comparison`, `udl-through-directive`,
  `range-for-adl-begin-split-refused`, `range-for-member-kept`,
  `binding-get-split-refused`, `implicit-conversion-kept`; review 2's
  `r6a_adl_suppressed`, `r6b_builtin_enum` (refused as
  `operator_captured`), `rangefor_begin` (the hook stays by S4);
  `operator-arrival-nontemplate-kept-and-verified`,
  `s4-pointer-parameter`, `s4-template-argument`, `s4-dependency-template`,
  `s4-no-root-parameter-moves`, `readonly-template-adl-split-refused`.
- Mutations: an ADL call left unqualified when its callee's side
  differs from its arguments'; an operator use not examined; a
  range-`for` skipped.
- STOP: an implicit lookup the tree does not show at all: list it for
  KM2; it must be refused by construct, not skipped.

**R4. Directives, using-declarations, aliases, friends** (M;
**critical path**)
- Does: §7.
- Needs: F1, F2 (the directive fact), R1; WP-143 for the verify half
  of its tests.
- Tests: `directive-none-moves-untouched`, `directive-paired`,
  `directive-retargeted`, `directive-destination-undeclared-qualifies`,
  `directive-pair-captures-qualified`, `using-decl-respelled`,
  `using-decl-split`, `using-decl-class-scope`, `alias-retargeted`,
  `alias-kept`, `alias-mixed-uses-respelled`, `friend-qualified`,
  `friend-unqualified-redeclares`, `friend-hidden-moves-with-class`;
  review 2's `udir_qualified` and `udir_in_namespace` (both
  `unpaired`), `directive-captured-in-own-file-respelled`,
  `directive-captured-declaring-name-ignored`.
- Mutations: a pair inserted before the destination is declared; a
  retarget when a stayer is reached; an alias retargeted from one
  observer's uses.
- STOP: a directive case whose verification WP-143 does not cover:
  return it with the fixture.

**R5. Macros: tier 2 at the definition; uncovered ranges** (M)
- Does: §9.2 to §9.4.
- Needs: R1, F2.
- Tests: `macro-body-agreed-edited`, `macro-body-disagree-refused-grouped`,
  `macro-never-expanded-uncovered`, `macro-opens-namespace-agreed`,
  `macro-opens-namespace-readonly-pins`, `macro-crossing`,
  `macro-arg-pasted-refused`, `macro-arg-stringised-refused-until-gstr`,
  `uncovered-unsubstituted-argument`, `uncovered-lists-old-root-tokens`,
  `uncovered-closed-by-second-database`; Demo 2's two `PassSupport.h`
  sites as a corpus test.
- Mutations: an edit at a definition with one dissenting expansion; an
  expansion in another observer ignored; an unparsed argument not
  reported.
- STOP: a body token whose file range in the definition Kiln's record
  does not give exactly.

**R6. Dependent names** (M; needs R1, V2)
- Does: R9.
- Tests: `dependent-found-set-stays-qualified`, `dependent-split-refused`,
  `dependent-adl-at-instantiation-refused`, `dependent-uninstantiated-witness`.
- Mutations: a dependent call qualified though an instantiation found
  its callee by ADL alone.
- STOP: as V2's.

**P1. The report and repair** (M)
- Does: §11.2, §11.3: grouping, pin sets with their costs, JSON form.
- Needs: C1.
- Tests: one per group kind; `report-groups-by-macro-not-expansion`;
  golden reports for rung 1.
- Mutations: refusals listed per expansion; a pin set that does not
  make its site edit-free (checked by re-planning in the test).

### 17.4 Wave 4 (the corpus)

**H2. `xtask corpus migrate`: the ladder** (M; **critical path**)
- Does: §13: rungs 1 to 3, the pre-checks, baseline and post-image
  build and `check-llvm`, budgets recorded and enforced, variant 1p.
- Needs: C1, V1; WP-143 merged.
- STOP: any budget line of §13.4 passed; any pre-image test failure.
- Cost: rung 1 under 10 min without the build.

**G1. Derived edits and the generated check** (M; **critical path**
for rung 3)
- Does: §10.
- Needs: C1; WP-165.
- Tests: `generated-fragment-untouched`, `generated-derived-edits-verify`,
  `generated-check-token-equal`, `generated-check-lists-difference`.
- Mutations: a derived edit written into the source edit set; white
  space counted as a difference; a missing token not listed.

**H3. LLVM's companion patches** (L; **critical path** for rung 3)
- Does: §13.5, driven by G1's check and by `check-llvm`.
- Needs: G1, H2, rung 2 passed.
- STOP: an emitter whose output cannot be made token-equal without
  restructuring the emitter (return it; the alternative is a pin).

**SC1. Claim blobs** (M; before rung 3)
- Does: §14.2.
- Needs: C1; measured on rung 1 and 2 first.
- Mutations: votes not multiplied; a context digest that omits a
  macro the file reads.
- Cost: reduce input for rung 2 at least 10 times smaller; rung 3
  reduce inside §13.4.

**EQ. The equality test against 08's L2** (S; when 08's L2 package
lands)
- Does: both paths on H1's fixtures and on rung 1; edit sets byte for
  byte.
- STOP: any difference: it is a defect in one of the two or in §6; it
  goes to both designers.

### 17.5 Order and the critical path

```
wave 1:  F1  F2  R3a  H1  V2-design  V3-design
wave 2:  S0  M1  R1  V1  V2  V3
wave 3:  C1  R2  R4  R5  R6  P1
wave 4:  H2  G1  SC1  H3  EQ
```

**Critical path to rung 1:** F1, F2 → M1, R1 → C1, R2, R4 → H2, with
V1, V2 and WP-143 landed. **To rung 3:** plus R5, R6, V3, G1, SC1, H3,
WP-150 stage 3, WP-156, WP-165.

**Early for the operator's real migration**, in this order: S0 (the
survey runs on the real codebase as soon as F2 exists and says how far
it is from migratable); the verify-side packages already in flight
(WP-143, 144 2b, 172, 150 stage 3) and V1, V2, V3, because with them a
migration made *by any means* (even by hand) can be verified; then the
plan side. The design work V2-design and V3-design is in wave 1 for
that reason.

The in-flight packages keep their own plans; this plan adds nothing to
them but the dates they are needed by (§12.2).

## 18. Open questions

For the operator: O1 to O6 of §1.3.

For the coordinator:

1. **R6b (iii)**: operators that arrive as candidates are proved by
   digest equality and not predicted, except the greedy-template shape.
   Review 2 asked for a stated choice; this is it. If the operator
   wants no finding to appear only at verify time, the alternative is
   to refuse every operator use whose name the destination declares,
   which on a real destination is most of them.
2. **F1 and 08's E2b**: one package, and whose. 09 proposes F1 now
   (M4 is the product path) with 08's designer reviewing the format.
3. **KM3** is drafted from a reading of Kiln's specification, not from
   a test; the Kiln agent's answer may be "already there".
4. **Rung 2's slice** is to be chosen from the survey; `ExecutionEngine`
   is a guess.
5. **The M4 exit criterion** in 06 says "an owned subset of LLVM".
   This design reads it as rung 3 and leaves assertions-on (rung 4) to
   the operator's answer to O2; 06's M5 row still holds "multiple
   configurations" as a feature, of which rung 4 uses only "more than
   one database".
6. **S2's default** changes the result on the real codebase visibly
   (O4); it should be confirmed before S0 is briefed.
