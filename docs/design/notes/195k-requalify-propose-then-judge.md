# Design 195-K: the requalification engine, propose then judge, re-cut to what Kiln has (Fable, 2026-12-02)

Read: the brief; 195r whole; HANDOFF; 227r, 232r, 09 §5–§7; WP-194/195/244/245; `.build/review-234/findings.md`; Slip `origin/main` (`01da1e5e2`: `relocate/`, `slip_reduce/fold.rs`, `spec/migrate.md` §9, `tests/relocate_render.rs`, the ledger). Kiln `origin/main` `b7e409d96` (`kiln_ast/src/ns_lookup.rs`, `written_refs.rs`, `spec/ast.md` §4.3.1, §4.6, §23.8, BACKLOG); branches `ext/wp-4046` (`cc0ff5882`), `neon/wp-3994` (`d363fb3bb`: `spec/ast.md` §4.3.2–§4.3.3, `spec/driver.md`, `exact_path.rs`), `ext/design-3890`, `-3994`, `-4032`, `-4032-tags`, `-4032-requal`.

Ran: 19 clang++-19 probes, `docs/design/notes/195k-cxx/` (`sh run.sh` rewrites `RESULTS.txt`). Built nothing; no Slip or Kiln code was executed. Every statement about what Kiln's exact path does with an edit is read from its spec text on a branch, not run (§9).

## 0. Decisions

1. **Slip main has no requalifier.** `plan_unit` calls `plan_blocks` only. The thing 227r calls "the requalifier" is a test-only rewriter in `tests/relocate_render.rs` that respells hand-marked sites `$(spelling|name)`. In the product no row is owned by anything, so the answer to WP-234 F1 is: nothing writes `legacy::cf`; the `h_ent` ruling stands until package K3 (§4.4).
2. **195r's Kiln API does not exist and is not scheduled.** `relookup`, `lookup_as`, `spell`, `overlay`, `Answer`, `Kept`, `collisions()` are WP-3890 packages A2–A4 and WP-3887/3891: open, no implementer. Kiln main has an end-of-unit *set* query (`lookup_in_namespace` under `NsCounterfactual`), which Kiln itself says is never a row answer. Kiln's own line since 12-02 is: the view is a fast path, **the exact path (WP-3994) parses the edited program and "stage H" gives each written-reference row its verdict** (`ns-view-requal.md` §0: "which qualifier is right is never a view answer").
3. **So the engine is propose-then-certify, like Kiln's own exact path.** Slip *proposes* a spelling per row with a frozen three-line rule that compares placements (no lookup). Kiln *judges* the whole edited unit. Soundness rests on the judge alone; a wrong proposal costs an iteration or a refusal, never an image. 195r's closed arm table survives unchanged; only where the verdict comes from changes.
4. **New finding, the largest: Kiln models cut-and-paste; the migration never moves text.** M1 renames a root token where it stands and M3 inserts wrap headers. Both Kiln mechanisms assume declarations are removed and pasted "anywhere in an opening of the destination". Read against the specs, that makes the view refuse every class with an out-of-line member and every order question, and makes the exact path either refuse every block that holds a directive (D6) or unmap every member of a renamed opening (I-owner, I-entity). Proofs `ip1`, `ip2`, `ol1`. **Kiln request KR-1 (in-place re-homing on the exact path) blocks `lib/Support`.**
5. **A second gap:** `requal_admissible` covers *inserting* a qualifier before an unqualified leader. The commonest migration edit *replaces* namespace components of an existing qualifier (`legacy::x::T`, `void llvm::C::f() {}`, `using namespace llvm;`), and stage 0 denies every declarative row. **KR-4 blocks `lib/Support`.**
6. **What lands now** (no Kiln change): the placement world and row census (K1), then the proposer and claim writer as product code, judged by what Slip already trusts: the case driver's clang 19 and `slip verify` (K2). K2 replaces the test rewriter; its marks become the oracle. The CLI stays unwired (N-D2) until the in-map judge (K3) and wraps (K6).
7. **Relative spellings need no KQ-C.** The exact path judges any spelling, so "full path without `::`" and "fewest changed components" become reachable at K3, not at WP-3891.
8. **The fold owns placements, retargets and holds; the engine owns row spellings; reduce's unanimity makes observers agree.** A cross-observer "rung" part in the basis is designed (§2.9) but built only if K1's census shows contested proposals in shared headers.

## 1. What is true today

### 1.1 Kiln main `b7e409d96`, by real name

| Need | On main | Not on main |
|---|---|---|
| Set of `N::name` under a move | `kiln_ast::ns_lookup::{lookup_in_namespace, resolve_ns_path, ns_closure}`, `NsCounterfactual { new_ns, rehome_ns, add, remove }`, `NsRef`, `NewNs`, `NsLookup`/`NsFound`/`NsHow`, `NsUsingSet::NotRecomputed`, `NsViewError::{Unanswerable, NotPlainText, UsingNamesNothing, …}`. End of unit, "every placement", exact or refused | `floor` (4032 stage 1), exact ΔNames (stage 2), `NsSession` (stage 3); `View` and `RefIndex` are `pub(crate)` |
| Tag stability | inside the view (`tag_name_stable`, refusal `-layout:elaborated-tag`); rows `written_refs::{ElaboratedUse, ElaboratedOutcome}` | qualified out-of-line uses (WP-4055) |
| Preprocessor | PP1 → `NsViewError::NotPlainText` | PP2/PP3, macro event log (WP-4045, PR B) |
| Paste position | — | `kiln_driver::placement_admissible(ast, sm, pp, file, offset) -> Result<Placement { opening, prev, next }, PlacementReason>` (`ext/wp-4046`, merging) |
| Qualifier admissibility | — | `requal_admissible(session, row, qualifier, rooted)` (designed; after PR B) |
| Row verdict on the edited program | — | `kiln_driver::exact_path::run_exact_path`, `ExactPathEdit { file_edits, moves, paste_floor }`, `DeclMap { forward, unmapped }`, `UnmappedReason` (branch `neon/wp-3994`, stage 2 r3); **stage H is agreed and unimplemented** |
| Row replay | — | `relookup`, `lookup_as`, `spell`, `overlay`, `Answer`, `collisions()` (WP-3890 A2+, 3887, 3891: open) |
| Rows Slip reads | `WrittenRefs::{routes, routes_complete, udir_path, using_directive, holders}`, `Route { found, kind }`, `RefRole`, `how`, `AdlSet` bringers, searched operator names (3849), `Ast::friend_binding`, `FriendView::binding(friend, as_if)` (§23.8, stage 1a), `Ast::decl_order(sm)` (§4.6) | friend `found` on DEPENDENT rows (WP-4058) |

Slip's pin is `ad39b2f43`; everything here needs WP-241's pin move to ≥ `b7e409d96`, then #1092.

### 1.2 In place is not cut-and-paste (finding 4)

| Proof | Shape | Result |
|---|---|---|
| `ip1` | resident `acme::f(long)` before the moved `k`, `acme::f(int)` after it | renamed in place: `k() == 2`, same as before. Pasted at the end of the last opening: `k() == 1`. The view must answer for both; the migration only ever writes the first |
| `ip2` | a root opening with `#define`, `#ifdef`/`#else`, `#include`, `#undef` between members | renamed in place: compiles, same value. Nothing is cut or pasted |
| `ol1` | class in one opening, `C::m` and `C::v` defined in another | both openings M: fine. Class M, definitions' opening S: ill-formed (5 errors) |

Consequences, from Kiln's texts:
- **View (§4.3.1):** "a class with a member declared outside it is a partial move … the view cannot move a class member" → `Unanswerable` for most LLVM classes (Kiln's tally calls it `structural` and says it "needs an API to move them, not an arm"). An added declaration "has no place in the declaration order". Both are artefacts of pasting.
- **Exact path (`spec/driver.md`):** a `MovedDecl`'s original range must be covered by a replacement and its target lie in an inserted span, and D6 refuses any directive inside a removed span or a moved extent. If Slip instead sends only the token replacement, the opening's name differs (I-anchor), its members' owner does not map (I-owner → `OwnerUnmapped`), and the namespace's redeclaration group lands in two groups (I-entity poisons the group).

Slip already holds the fix on its side: the fold's members fact keys an out-of-line member definition by its class's unit, so "the members move with their class" is placement honesty (195r §2, H), not a Kiln residue, provided Kiln accepts in-place edits (KR-1).

### 1.3 A hint is not a verdict

`q1`: `legacy::f(Q, long)` moves beside a resident `acme::f(Q, int)`; the use respelled by referent, `::acme::f(Q{}, 1)`, compiles and returns 9, not 2. `c1`: an unqualified call kept in moved code compiles and returns 2, not 0. Neither is visible to a rule that reasons from the row; both are a `Changed` row in a parse of the image.

## 2. The engine (Q2)

### 2.1 Shape

```
world    : (unit, basis) → π                       Slip model, no lookup            K1
propose  : (row, π, rung) → Keep | Spell(c) | None  frozen rule P0, Slip policy      K2
admit    : (row, c) → Ok(identifiers) | Err(why)    Kiln (KR-4/KR-5); interim list   K2 → K4
judge    : (unit, edit set E) → verdict per row     Kiln exact path + stage H        K3
fix      : repeat propose/judge until E is judged as emitted (≤ 1 + L runs)          K3
```

`slip_refactor::relocate::requalify`, called from `plan_unit` beside `plan_blocks`. The judge sits behind `trait RowJudge` in `slip_kiln` (trusted base) with a hand-built fake for unit tests.

### 2.2 Input and output

**Input**, per translation unit: the parsed `Unit`; the rule; ownership; the basis (`BasisLookup`): block decisions (`BlockDecision { disposition, runs, refusals }`), stay set, the fold's U1/U3/U2 decisions for directives, aliases and using-declarations (WP-245), holds (kind 7), pins. Nothing else; in particular no other unit's result.

**π (the world).** For every lexical namespace-scope declaration `m` (through linkage and `export` blocks; out-of-line member definitions, friends' carriers and nested openings included): `π(m) = M` if `m`'s root opening is renamed by `plan_blocks` and `m` is in no wrap run that a wrap claim is actually emitted for; `S` if under the root otherwise; `Out` if not under the root. π is read from the plan's claims, never from the stay set. **H is a precondition:** a unit whose σ differs from π is a block refusal at the fold (195r §2); the engine asserts it and fails the map if it sees one (a broken basis).

**Output:** `replace` claims (the whole written name, R12, as `spelled(K, …)` pieces: structural, never strings), `keep` votes at every examined row, `refuse` claims with a closed reason and pins, consulted entries, counters `m4.rq.*`, and one bit per plan, `certified` (§2.7).

### 2.3 Who owns a row (closed; first match)

| Class | Kiln facts read | Owner | Ever edited |
|---|---|---|---|
| L local | found in a block, parameter, class (bases), template-parameter or enumeration scope | nobody (09 R2(0)) | no |
| X read-only / uneditable | file class; tier of the tokens (R8, R12) | fold hold `h_ro`, or `refuse(not_owned / macro_body / crossing)` | no |
| O operators, literal suffixes, token-less | `RefRole::{Operator, UdSuffix}`, `TokenLessSelection` | fold holds `h_op`, `h_imp` | no |
| A ADL-found names, dependent ADL rows | `how == Adl`; `SpecRef`/`SubstRef` with `how == Adl` | fold holds `h_named`, `h_dep` | no |
| T declaring tags | `ElaboratedOutcome::Declared`, or `Found(E)` where every declaration of `E` is a moved elaborated use | nobody; S7-style tie of carrier and `E` | **never** |
| D declarative names | using-directive and alias targets, using-declarators (fold's U1/U3/U2 decision = the retarget); friend declarators (`friend_rule`, WP-244a); qualified declarator-ids, base specifiers, specialisation targets (R7) | engine, declarative arm | yes |
| N named references | everything else: role `Type`/`Template`/`Expr`/`Concept`/`Nns` leader, `how` `Unqualified`/`Qualified`/`Both` | engine | yes |

Every row is *judged* whatever its class. Ownership decides only who may propose an edit.

### 2.4 The arms (closed; unchanged from 195r §3.3 except the verdict's source)

| Arm | Premise | Result |
|---|---|---|
| E0 | the row is as written in the judged image and its verdict is `Same` | `keep` |
| E1 | class D or N; candidate `c` admitted; the row's verdict in the judged image with `c` is `Same` | `replace` by `c` |
| E2 | verdict `Changed`, or `Kept` from any replay judge, and: class L/X/O/A/T, or the ladder is exhausted, or `admit` is `Err` | `refuse`, 09's reason for the class (`not_owned`, `macro_body`, `crossing`, `dependent`, `adl_hold`, `dangling_target`, plus `tag_declares`, `collision`), pins §2.8 |
| E3 | verdict `Unmappable(why)`, a `DeclMap` unmapped reason on the row's declaration, an `ExactPathError` for the unit, or no judge at this level | `refuse`, cause `kiln/<why>`, pins §2.8 |

- **`Kept` is not `Same`.** Stage H compares the selection in a real parse, so it has no `Kept`; the row stays in the table for a replay judge. E0 never takes it. For a respellable row it goes up the ladder; otherwise E2.
- **Tag rows that declare are never qualified** (class T): `struct ::acme::F *` declares nothing (Kiln RQ1, RQ2). A non-`Same` verdict there is `refuse(tag_declares)`, pins = the carrier's unit and the tag's.

### 2.5 The proposer P0 and the ladder (policy, frozen by spec)

- `found(r)`: the `found` declarations of the row's routes; without routes, the declaration the row records (a using-shadow counts as itself). `side_found(r)`: their common π, `Out`, or `Split`.
- `side_text(r)`: `S` if the written name starts at the root's own name or above it (`legacy::…`, `::legacy::…`, `outer::legacy::…`); else π of the declaration that holds `r`.
- **P0: propose `Keep` iff `side_found ∈ {Out, side_text}`; `Split` proposes nothing (E2 `dependent`/`adl_hold` by class); otherwise `Spell`.** Class D rows take the fold's decision or `friend_rule` instead. This is 09 R2(a)/(b) reduced to a comparison of placements. It keys on **the found declaration's placement, never the entity's side or key** (§4.4).
- Ladder for `Spell`, target = the namespace view holding `found(r)`: rung 1, the written qualifier with only its changed namespace components replaced (qualified names only; `::` kept if written); rung 2, the full path, no `::`; rung 3, the full path with `::`. Unnamed components are left out and inline ones written only where the row wrote them (R4); Kiln returns the identifiers (KR-5; interim §5).
- **No round extends P0.** A case P0 gets wrong is the judge's case. A reviewer finding lookup reasoning in the proposer reports fix-up infrastructure.

### 2.6 The judge, in three levels

| Level | Verdict from | Where it runs | State |
|---|---|---|---|
| J0 | clang 19 on the image, then `slip verify` (per-entity digests, spelled obligations) | the case driver and the corpus tier, after apply | today |
| J1 | `run_exact_path`: `ExactPathError`, `DeclMap.unmapped` | in map, per unit | 3994 stages 1–3 + KR-1 at the pin |
| J2 | stage H: `Same \| Changed { pre, post } \| Unmappable(reason)` per row, every row exactly one | in map, per unit | stage H + KR-2 |

Under J0 the engine emits each `Spell` at a fixed rung (rung 1 for qualified names, rung 3 for unqualified: what the reference rewriter writes today) and marks the plan uncertified. Under J2 it starts at rung 1 or 2 and climbs.

Verdict map at J2: `DeclMap` `SignatureChanged`/`Ambiguous` on a declaration → `collision` or `dangling_target` at its declarative row (E2); `ReferentUnmapped`, `MacroExpansion`, `NonContiguousExtent`, `Synthesized`, `NoExtent` → E3 with that name; `InputDrift`, `ConfigMismatch`, `FloorViolation` → the unit's map fails (not a refusal: a broken run).

### 2.7 Order, the fixed point, and what "certified" means

```
E := renames + wraps + class D proposals + class N proposals at the start rung      (V6: D first)
repeat at most 1 + L times (L = 2):
    J := judge(unit, E)
    J has new errors          → rows in the attributed declarations climb one rung;
                                 a declaration that errs at the top rung is refused (image_error)
    rows with verdict ≠ Same  → climb if admitted, else refuse and restore the row as written
    nothing changed in E      → stop
```

- **J-fix (normative):** a plan is **certified** iff the last judged edit set is exactly the emitted one, every non-refused row is `Same` in it, every retargeted declaration is mapped (V6), and the plan has no refusal. Proof `j1`: a use judged `Same` with the alias retargeted is ill-formed once the alias edit is dropped, so a verdict never outlives a change to E.
- **V6 order** is therefore: class D rows are proposed first (other proposals read their retarget), and no verdict of another row is accepted from an image in which a retargeted declaration is not itself mapped and `Same`.
- A plan with a refusal is uncertified; its other claims are still voted (reduce does not apply a refusing round as final). **A round is certified iff every plan is and reduce contests nothing.** Then each unit's judged image, restricted to the files it reads, is the applied image restricted to them, which is the whole parallel argument.
- **V11 collisions** need no by-name list: a mover that collides with a resident makes the image ill-formed (attributed error at the mover) or merges two redeclaration groups (`Ambiguous` by I-entity). Both are `refuse(collision)`, pin = the mover. The fold's `existing` fact and S5 remain the planner for it.
- **Floor (C-B).** F = the last declaration of `Ast::decl_order` that precedes the unit's first edit in translation order (`None` if there is none). The engine checks, by declaration order and never by byte offset, that every edit site is at or after F, else `refuse(floor_violated)`; F goes to Kiln as `paste_floor`, which re-checks it on the real image.
- **`placement_admissible`** is asked for every *insertion* offset: wraps (WP-194), a paired directive (U1), the second declaration of a split using-declaration (U2). `Ok(p)` must have `p.opening` equal to the opening the fold named and lie at or after F; `Err(why)` is `refuse(placement:<why>)` with the block's movers. A rename inserts nothing and asks nothing.
- **Admissibility** is asked once per proposed candidate, before judging (§5 KR-4).

### 2.8 Pins

Pins are movers only, from Kiln's rows, in this order until non-empty: (1) the unit holding the row, and the units of `found(r)`; (2) the units of the `post` side of `Changed`; (3) every mover of this unit whose declared name is a name the row looked up (the row's `names`, WP-3849/3885: name equality, no lookup); (4) `pin none`, reported with the verdict. 195r's overlay check of a pin set is dropped: an exact run per candidate set costs a parse. A pin is checked by the next round instead, which re-folds and re-judges. Every non-empty set changes the basis, so rounds terminate; (3) leaves no declaration of the looked-up names moving, so it cures every class except namespace existence, which (1) covers. `pin none` is counted (`m4.rq.pin_none`) and must be 0 on the suite.

### 2.9 Determinism and the parallel story

- A plan is a pure function of (unit, basis, rule, ownership, Kiln). Kiln's `DeclMap` is specified as byte-identical whatever the proposer or sweep order. No wall clock, no map iteration order: rows in `WrittenRefId` order.
- **Shared headers.** Each observer votes its own claims at each site of a header; reduce requires unanimity (`contested` otherwise). That is unchanged and is the only cross-unit mechanism the engine needs for *correctness*.
- **What is the fold's and what is the engine's.** The fold: placements, retargets, holds, stays, pins: everything two observers must agree on *before* judging. The engine: one row's spelling, which only a parse of that unit can judge.
- **Convergence of contested rungs.** Two observers can certify different rungs at one site (one keeps, one needs rung 3). Refusing with pins would make things stay that need not. Design, built only on evidence (K5): reduce records, for a site contested only by rung, `rung_floor(file, offset) = max`, in a new basis part; the next round every observer starts that row there. A full rooted spelling is normally `Same` wherever a shorter one is; where it is not, the site is truly contested and refuses. K1 measures the need today, without a judge: the number of sites in shared headers where observers' P0 proposals differ.

### 2.10 Cost

One extra parse of the unit per judged iteration: 1 in the common case, at most 1 + L. Kiln's table: parse plus map 230 ms at 34k declarations, 1.1 s at 153k. Two ASTs are alive during a run, so the per-worker memory budget doubles and `slip` runs fewer workers per GiB; K7 reports round time and VmHWM against the same round without the engine. The view is not on the hot path at all.

## 3. Q1: 195r's packages, re-cut

| 195r | Kiln records, by name | Does now (`b7e409d96`) | Refuses until |
|---|---|---|---|
| S4 postworld | basis only for π. For hints: `NsCounterfactual` lowering (`new_ns` for absent `to` components, `add` + `remove` per namespace member). `overlay`, `relookup`, `lookup_as`: **missing, not coming in that form** | **K1:** π, row classes, census, no edits | hints: out-of-line members (`structural`) until KR-6; unused before K3 |
| S5 names (KQ-A) | KQ-A row API: **missing**. `lookup_in_namespace`, `resolve_ns_path`: a pre-screen only | **K2:** P0 proposals at fixed rungs, judged J0 | certification of every row: stage H + KR-1 (K3). Declarative rows and replaced qualifiers: KR-4 (K4) |
| S6 calls (KQ-B) | KQ-B: **missing** (3887 open). `routes`, `AdlSet`, searched names feed the fold's holds (WP-234) | never respelled; holds plan retention; J0 rejects arrivals | arrivals and v2a-class selection changes judged in map: stage H (K3), with reversed/rewritten compared (KR-2) |
| S7 unqualified (KQ-C) | KQ-C: **missing** (3891 open); not needed | rung 3 only (`::`) | rungs 1–2: K3 (the exact path judges any spelling) |
| S8 row oracle | stage H is a parse of the image | J0 is the oracle; mutant-judge suite (§6) | — |
| S9 LLVM | — | census after K1; verify-judged images after K2 | certified rounds: K3 + K6 |

Each Kiln landing flips arms: 3994 + KR-1 → E3 `kiln/no-judge` becomes J1 answers; stage H → E0/E1 certified; KR-4 → class D and replaced qualifiers leave E2; `requal_admissible` → Slip's interim allow-list is deleted; 4032 stages 1–3 + KR-6 → fewer exact iterations (hints), nothing else.

## 4. Interplay with main (Q3)

### 4.1 227r's holds
- **Does a hold make an engine row unnecessary?** It removes the row from *proposing* (classes X, O, A never get a candidate), not from *judging*: a held row can still change by an arrival (227r's open P4). At J2 that is a `Changed` verdict → E2, so P4 closes without WP-3886 part E.
- **Does the engine need a hold the fold lacks?** Yes, and it has the mechanism: an E2 refusal on a non-respellable row pins §2.8's units, which the next fold stays. That is a hold discovered by Kiln's word. Each one is counted (`m4.rq.hold_gap`, by 227r class); a non-zero count on the suite is a WP-234 defect or a P4 arrival, and lands as a test. No new fact kind.

### 4.2 verify-U (C-D (a))
Verify stays the independent proof on the applied image and reads nothing from the judge: per-entity digests under the rule's mapping; for each engine `replace`, the spelled obligation that the name at that site denotes the image of key `K` (`spec/verify.md` §10); alternates for retargeted directives and aliases (WP-143); FD-1's friend digest. New obligation on the engine's side: **every edited name carries its obligation, and a `keep` carries none**, so a wrongly kept row is caught only by its holder's digest. That is why J2 exists, and why the mutant-judge suite (§6, K3) requires verify to reject every image a lying judge lets through.

### 4.3 FD-2 / WP-244a
This design supplies the caller. `friend_rule` is class D's proposer for friend declarators: `Keep` → rung 0, `Respell`/`Qualified` → a candidate, `Tie` → never edited. 244a is un-held and lands as K2b, with K2. Its judge: J0 through FD-1's digest (WP-238); J1 through `DeclMap`'s friend targets (I-sig). `FriendView::binding(friend, as_if)` is a pre-screen only (it answers for pasted programs). An `Ordinary` friend's keep (ledger row 91) stops being a special rule: it is a rung-0 proposal judged at K3.

### 4.4 The C-linkage row (WP-234 F1)
Proofs: `c1_pre` exit 0; `c1_post_kept` exit **2** (silent); `c1_post_requal` (`::legacy::cf(1)`) exit 0; `c1b` (an owned block that moves also declares it): kept, exit 0.
- **Today:** no product code writes that row, so 227r §2.3's "requalifier's row" exemption has nothing behind it. The ruling `h_ent` for a `c_linkage`-keyed entity with no fold entity is right and stays.
- **In the engine:** it is an ordinary class N row. P0 reads the *found declaration's* placement (the dependency's declaration: `S`), the holder is `M`, so it proposes `::legacy::cf`, target = the S view. A rule keyed on the entity's side or key gets this wrong, because one C entity has a home per declaration; mutant M-c in K2 pins it. `c1b` shows why the judge decides and not the rule: there the kept spelling is also right.
- **At K3** the hold is narrowed back (the row becomes the engine's), and `adl_hold_c_linkage_entity_in_two_view_root` flips from "held" to "respelled, certified" in both variants.

## 5. Kiln records still needed (Q4)

Ready to send. "Blocks" means: no certified `lib/Support` round without it.

**KR-1. In-place re-homing on the exact path. BLOCKS.**
> Slip's migration never cuts or pastes. It replaces the root name token of an opening (`namespace legacy {` → `namespace acme {`), and around a run of members that stay it inserts `}` + a reopened header before the run and the reverse after it. Members keep their bytes and their place in translation order. As specified, `ExactPathEdit` cannot say this: `moves` needs the original range removed and the target inside an inserted span, and D6 refuses any directive in a removed span or a moved extent; with the token replacement alone the opening fails I-anchor (name), its members I-owner, and the namespace's redeclaration group lands in two groups (I-entity).
> ```cpp
> // r1: every member must map; the view today also refuses C (out-of-line members)
> namespace legacy {
> #ifdef NDEBUG
> constexpr int mode() { return 0; }
> #else
> constexpr int mode() { return 1; }
> #endif
> struct C { int m() const; static int v; };
> }
> namespace legacy { int C::m() const { return v; } int C::v = 4; }
> // edit: both `legacy` tokens → `acme`. Expect: mode, C, C::m, C::v mapped; `legacy`'s two
> // openings map to openings of the created `acme`.
> // r2: a wrap. namespace legacy { struct A {}; struct B {}; struct D {}; }  B stays:
> // namespace acme { struct A {}; } namespace legacy { struct B {}; } namespace acme { struct D {}; }
> ```
> Shape (yours to change): `ExactPathEdit.in_place: InPlaceMove { renamed: &[(DeclId /*opening*/, &[Symbol] /*header path*/)], wraps: &[WrapRun { opening, first, last }], retarget: &[(DeclId, Side)] }`. Kept members certify I-anchor as kept text and I-owner against the declared image of their opening; a namespace entity is compared as (namespace, side), so the declared split is not an I-entity violation; inserted headers are in the "inserted by the edit" class. This is 3890 §3.1's `placed` with exceptions, applied to the path that really parses.

**KR-2. Stage H, with three conditions added to the agreed ones. BLOCKS.** (a) Under KR-1, a row naming a namespace under the root is `Same` iff it finds a side of that namespace, and a directive, alias or using-declarator row iff it finds the side `retarget` declares. (b) A kept row's selection includes the candidate kind (plain, rewritten, reversed) and the using-declaration found through; your `v2a` must be `Changed`. (c) The verdict table is readable without keeping the second `Ast` alive (memory per worker).

**KR-3. New errors, attributed. Blocks convergence, not correctness.**
> `run_exact_path` answers `InvalidMove` for any new error. Slip needs `NewErrors(Vec<{ diag, loc_in_p_prime, decl: Option<DeclId>, row: Option<WrittenRefId> }>)`: `decl` the innermost written namespace-scope declaration of P whose shifted extent holds the location, `row` when the location is a row's token. Repro `e1_post_two_errors.cpp`: two errors, in `k1` and `k3`; `k2` must not be named.

**KR-4. Admissibility of replacing an existing qualifier, declarative rows included. BLOCKS.**
> `requal_admissible` is specified for inserting before an unqualified leader, and denies `DeclarativeRow`. The migration's commonest edits are neither: `legacy::x::T` → `acme::x::T` in code that stays; `void llvm::C::f() {}` and `llvm::cl::opt<…> X;` at file scope of every `.cpp`; `using namespace llvm;`; `namespace L = legacy::x;`; `using legacy::f;`. Shape: `respell_admissible(session, row /*the Nns leader*/, replaced: u8 /*leading namespace components*/, target: NsRef, rooted) -> Result<Vec<Symbol>, RequalReason>`, same closed reasons (`QualifierGlues`, `QualifierIsMacro`, `InsideMacroInvocation`, …). On the exact path a declarative row is certified by I-sig, so only the textual and declaring-form checks remain.

**KR-5. Kiln returns the identifiers (the 3890 `spell` rule). Shape only.** `requal_admissible` and `respell_admissible` take the target namespace (`NsRef`, or (namespace, side) under KR-1) and return the components, instead of taking `&[Symbol]` from the client: otherwise the unnamed/inline rule exists twice. Interim in Slip, one ledger row: components read from the namespace declarations' own names, accepted only if `resolve_ns_path(ast, cf, tu, path)` returns the target.

**KR-6. The view in place (positions known, lexical members placeable). Does not block.** Only if K7 shows exact iterations worth saving; it is 3890 A2. Not asked now.

Already in flight and relied on: 3994 stage 3 (`std::__cxx11`: without it every row naming `std::string` is `ReferentUnmapped`; **blocks**), PR B / WP-4045 (for `QualifierIsMacro`; blocks KR-4), #1092, WP-4042 (token-less rows in stage H: counted on LLVM first), WP-4058 (244b only). Not needed any more for the migration: WP-3890 A2–A4, 3887, 3891, 3886 part E, WP-4038 (no directive is ever moved).

## 6. Packages, in order (Q5)

| # | Package | Who | When | Trusted base |
|---|---|---|---|---|
| K0 | This note on main; KR-1–KR-5 sent; F1 ruling recorded; WP files | coordinator | now | — |
| K1 | World and row census | neon | now (on WP-241's pin) | no |
| K2 | Proposer, ladder, claims; the render harness driven by the engine (J0) | neon | after K1 | no (review as every unit) |
| K2b | WP-244a `friend_rule` as the friend arm | neon | with K2 | yes (its WP) |
| K3 | In-map judge and J-fix | neon; fix rounds ≥ 2 Opus here | 3994 stage H + KR-1/2/3 at the pin | **yes** (`slip_kiln`, L: two reviews) |
| K4 | Kiln admissibility and identifiers replace the interim list | neon | KR-4/5 + PR B at the pin | yes (`slip_kiln`) |
| K5 | `rung_floor` basis part | neon | only if K1/K7 show contested rungs | yes (`slip_reduce`, `slip_model`) |
| K6 | Wraps wired with `placement_admissible`, floor check, CLI caller (N-D2 removed) | neon (WP-194 FR6 resumes) | #1092 at the pin; after K3 | yes (`slip_apply` path) |
| K7 | LLVM `lib/Support` ladder | coordinator | after K1, K2, K3, K6 | — |

**K1.** `requalify/{world.rs, rows.rs}`; counters; no claims.
- Tests: `rq_world_all_movers_block`, `_mixed_run_unwired_is_m`, `_linkage_block_member`, `_nested_opening`, `_out_of_line_member_takes_its_opening` (`ol1`), `_h_violation_fails_map`; one `rq_row_class_*` per row of §2.3, including `_declaring_tag`, `_finds_moved_tag`, `_c_linkage_found_decl_side` (`c1`).
- LLVM: census of `lib/Support`, `llvm ⇒ acme`: rows by class and by P0 outcome; **sites in shared headers where observers' proposals differ**; identical output on two runs.
- Mutants: π from the stay set (killed by `_mixed_run_unwired_is_m`); linkage members skipped; class T read as N; found side read from the entity.
- Deletes: nothing. Stop: a row that fits no class is a table bug raised with the coordinator, never a default arm.

**K2.** `requalify/{propose.rs, spell.rs, claims.rs}`; `plan_unit` gains the writer behind `Judge::Deferred`.
- Tests: the two-view cases `rq_two_view_dep_type_from_moved_code`, `_mover_from_staying_code`, `_detail_on_both_sides`; `rq_c1_clinkage_respelled_rooted`, `rq_c1b_clinkage_kept`; `rq_q1_resident_overload_is_rejected_by_verify`; `rq_j1_alias_retarget_then_use`; `rq_ip1_resident_before_and_after`; `rq_tag_declares_never_qualified` (RQ1, RQ2); `rq_qualified_declarator_at_file_scope`; every probe of `cxx/` as a fixture with its clang status.
- **The harness oracle:** `relocate_render` runs each case twice, by marks and by the engine. At every marked site the engine writes the mark's bytes, or a spelling clang and verify accept, listed; an unmarked edit must be accepted by both; a refusal where a mark expects an edit is listed with its reason. Required: 0 engine images that verify accepts and clang rejects, 0 that verify accepts where the marks' image differs in exit status.
- LLVM: `lib/Support` image built from K2's claims on the read-only corpus copy: edits by rung, refusals by reason, verify's rejections by class.
- Mutants: M-c (side from the entity: killed by `rq_c1_*`); "always keep", "always rung 3", "rung chosen by row id parity": **none may produce an image verify accepts that differs from the pre-image's behaviour** (proposer independence); a claim covering part of a name (R12).
- Deletes: the mark rewriter's own side logic (marks stay as data). Stop: any case that needs P0 to reason about scopes, directives, hiding or overloads is recorded as a K3 case and refused; P0 is not extended.

**K3.** `slip_kiln::exact` (edit lowering from claims, `RowJudge`), the loop of §2.7, verdict map, pins.
- Tests: Kiln's A1–A5, B1, B2, C1, C2, v2a, k1–k8 as Slip cases with the expected arm; `rq_fix_judged_equals_emitted` (`j1`); `rq_v6_retarget_unmapped_voids_readers`; `rq_collision_resident_same_signature`; `rq_floor_violated`; `rq_image_error_attributed_to_k1_k3` (`e1`); `rq_hold_gap_arrival_refuses_with_pins`; `adl_hold_c_linkage_entity_in_two_view_root` flipped; 195r's carried findings (d-e1, d-e12, d-e13, d-e15, e1f, e1h, e1i, e1j, m3c) each ending in a certified image or a refusal that cures.
- **Mutant-judge suite:** verdict forced `Same`; `Unmappable` read as `Same`; `Kept` read as `Same` (fake judge); judged set ≠ emitted set; retarget check skipped; errors ignored. Each must be rejected by verify on the wrong-image suite (245 cases today), or the hole is a verify finding.
- LLVM: `lib/Support` rounds to convergence: certified plans, refusals by reason, `pin_none` = 0, `hold_gap`, exact runs per unit (mean, max), round time and VmHWM.
- Deletes: `Judge::Deferred`'s fixed rungs in map. Stop: more than 5 % of `lib/Support` units answered by `ExactPathError` or more than 2 % of rows `Unmappable` → stop, send Kiln the tally by reason, do not work around. The Fable trigger applies as written.

**K4** deletes the interim respellable list and the path derivation (two ledger rows). Tests: one per `RequalReason` (Kiln's RQ1–RQ9 twins). **K5:** `rq_rung_floor_two_observers_converge`, `_true_contest_refuses`. **K6:** WP-194's own tests; `rq_placement_<reason>` for each `PlacementReason`; the `wp194_world_*` tests un-ignored. **K7:** the table of 195r §5 re-measured; fresh `acme` and `__gnu_cxx`.

Not part of 195-K but consumed: WP-245 (DU-1) gives class D its U1 decisions; WP-234 gives the holds.

## 7. Spec (Q6)

New `spec/migrate.md` **§11 Requalification** (K1 writes 11.1–11.3, K2 11.4–11.5 and 11.8–11.11, K3 11.6–11.7):

11.1 terms (row, written name, leader, lexical unit, π, found declarations, namespace view) · 11.2 the world and H · 11.3 row classes · 11.4 P0 and the ladder · 11.5 admissibility · 11.6 judge levels and the verdict map · 11.7 the fixed point and certification · 11.8 claims, votes, subjects, obligations · 11.9 reasons and pins · 11.10 floor and placement · 11.11 counters `m4.rq.*`.

Normative rules:
- **RQ-1** π is read from the plan's claims; a unit with σ ≠ π fails the map.
- **RQ-2** Every row is in exactly one class of 11.3; there is no default.
- **RQ-3** P0 reads placements and Kiln's `found` only. It never reads a scope, a directive, a hiding relation or an overload.
- **RQ-4** A side is taken from the found declaration, not from its entity.
- **RQ-5** Only classes D and N are ever edited; a class T row never.
- **RQ-6** A written identifier comes from Kiln (11.5), as structured pieces covering the whole name.
- **RQ-7** E0 and E1 need `Same`. `Kept`, `Changed`, `Unmappable` and "no judge" are never `Same`.
- **RQ-8** A plan is certified iff the judged edit set is the emitted one, every non-refused row is `Same`, every retargeted declaration is mapped, and it has no refusal.
- **RQ-9** Class D proposals precede class N; no verdict is taken from an image whose retargets are not `Same`.
- **RQ-10** Every edit site is at or after F in declaration order, else `floor_violated`; every insertion offset has `placement_admissible` `Ok` in the fold's opening.
- **RQ-11** A refusal pins by 11.9 in order; `pin none` is reported with the verdict.
- **RQ-12** Verify reads nothing the judge wrote.

Amended: §9 (N-D2 removed at K6; `plan_unit`'s writers), §2.2 kind 7 (`h_ent`'s C-linkage clause removed at K3), §5 (`RungsPart`, K5), §8 (new reasons).

Ledger: **closes row 90** (K2b) and **row 91** (K3). 195r's rows 61–66 and 96 lived on the unmerged 195 branch; main has nothing of theirs to close. **Opens two interim rows**, both closed by K4: Slip's respellable allow-list (Kiln: `requal_admissible`/KR-4) and the namespace path derivation (KR-5).

## 8. For the operator

1. Today nothing in Slip respells a reference; the engine is designed as "Slip proposes, Kiln's parse of the edited file judges", so a wrong guess can cost time but cannot produce a wrong image.
2. Two packages start now and need nothing from Kiln: they give the first real `lib/Support` numbers (how many references change, how many verify rejects) and replace the test-only rewriter.
3. A *certified* `lib/Support` migration waits on Kiln: the exact path with stage H (3994, in flight), plus two requests found here: edits in place (KR-1) and replacing an existing qualifier (KR-4).
4. Without KR-1 Kiln's current design would refuse most LLVM blocks (any `#if` inside a namespace, any class with out-of-line members); it is the item to press.
5. Kiln work that is no longer needed for the migration: 3890 A2–A4, 3887, 3891, 4038.

## 9. Not verified

- **How Kiln's exact path treats an in-place rename** (§1.2) is read from `spec/driver.md` and §4.3.3 on `neon/wp-3994`, a branch in fix rounds. If it already maps a renamed opening's members, KR-1 shrinks to the entity split and wraps. Ask before sending it as a defect.
- **Stage H** exists only as agreed conditions; its verdict type here is HANDOFF's wording.
- **Costs** in §2.10 are Kiln's quoted figures on standard-library units, not LLVM; the 5 % and 2 % stop thresholds in K3 are my choice, to be reset after the first tally.
- **P0's hit rate.** I did not run a census; K1 does. If P0 is wrong often, the cost is exact iterations (bounded by L), not correctness.
- **That `π` can be read from the claims `plan_blocks` writes for every shape** (macro-spelled openings, tier 2 votes): read from `spec/migrate.md` §9, not traced in code.
- **Reduce's handling of a refusing round** ("not applied as final") is from 09 §3.2 and HANDOFF, not from `slip_reduce`.
- **`ElaboratedUse` rows** are a public re-export on main; I did not check that they survive in the finished `Ast` Slip receives (the spec calls the evidence transient). If they do not, class T needs a Kiln record and K1 says so.
- The 245/329 case counts are the WP-234 review's.
