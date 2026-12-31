# Design 195-K addendum (195-Ka): H at the fold, names not rows, macro bodies, generated headers, and the road to a clean lib/Support plan (Fable, 2026-12-02)

> The class of rebuilt files was removed by WP-1021; §5's treatment of
> generated headers by that class is no longer in force. The input error for
> unlisted declaring files stays. A file is now owned or read-only
> (`spec/edits.md` §2.1).

Read: the brief; 195-K whole; 195r whole; WP-194, WP-234, WP-248 (branch `a729c4831`, `requalify/{world,rows}.rs`), WP-249, WP-250; `.build/review-248/findings.md` and the FR1 handback; `.build/inv-111/report.md`; `.build/review-194/f/findings.md`; HANDOFF; Slip `origin/main` `6f268cbc9` (`slip_reduce/src/fold.rs` dispositions and runs, `relocate/blocks.rs` `plan_blocks`/`plan_unit`, `spec/migrate.md` §4.4 and §9, `spec/edits.md` §2.1, design 09 §5 and §10, ledger row 49).

Ran: 5 clang++-19 proof sets, `.build/design-195ka/cxx/` (`sh run.sh` rewrites `RESULTS.txt`). Built nothing; ran no Slip or Kiln code. Every LLVM number below that is not quoted from inv-111 or WP-248 is a prediction, marked as one (§9).

## 0. Decisions

1. **195r S2 stays, and neither it nor WP-194 subsumes the other.** H gets one definition and three layers: the fold decides (a stayer of a renamed root gets a *run* or the root gets a *refusal with pins*), the wrap routine honours runs, and the map asserts that the emitted plan equals the decision. The fold rule is permanent; "wraps unwired" is only the mode in which no stayer counts as covered.
2. **Main is worse than the brief says.** WP-234 merged (`3ce2a90e7`) and removed the tie that refused 101 TUs. Those TUs now plan, with their H violations. Expected on main today: **132 of 141 TUs are wrong plans**, not 31. Still unexposed (N-D2). Package A1 is therefore first and urgent.
3. **K6 is split.** K6a = wraps emitted in `plan_unit` (WP-194 FR6), needs nothing unlanded from Kiln, and is what "lib/Support plans cleanly" waits for. K6b = floor check and the CLI caller (N-D2 removed), after K3 as 195-K says.
4. **F4: the reviewer's direction is accepted and sharpened.** P0 is evaluated once per *written name*, at its **anchor**: the first component whose found declaration is not a namespace. A row that names a namespace as a qualifier component proposes nothing and has no site. Given H, the answer is a function of the basis alone, so include order cannot change it (proof `ns1`).
5. **`rung_floor` (K5) is not needed on today's evidence and stays unbuilt.** All 357 contests are explained: 349 by F4, 8 by an H violation. Expected after A1 + A2: 0.
6. **Macro bodies:** K2 carries the *refusal* (class X, owned tier 2, pins that cure; for a rooted spelling the pins are the found units only, proof `mb1`). The *edit* is a new package K8 on Kiln WP-3876 (`uses_of`) plus one new request (KR-7). Its priority is set by a census counter A2 adds, not by guess.
7. **Generated headers:** build-tree files generated from owned inputs are `--rebuilt`, never left to the default. A migration run refuses to start on an unlisted file that declares under `--from`. Until derived edits (M4-G1) exist, units declared in a rebuilt file that opens the root are held (`S1g`).

## 1. The evidence, re-read

| Fact | Source | Consequence |
|---|---|---|
| 15,258 H violations, all π = M against σ = S, in 93 `Mixed` roots renamed whole, plus 1 root `Mixed` only for a skipped group | inv-111 §6 | H-F and D-skip (§2) |
| With the tie off: 0 unplanned refusals, H unchanged | inv-111 §5 (b), run 9 | after WP-234, every TU that reads a `Mixed` root plans wrongly: 132 TUs |
| `World::build` fails on any insertion claim | WP-248 FR1, F2 | π cannot be read once wraps exist; K6a owns that (§2.4) |
| A refused root gets `refuse` and no `replace` (`blocks.rs`, `anchor_refusals … continue`) | main | a root-level fold refusal needs no new map logic |
| WP-194 is 18.8k lines on a base of 11-30, at FR5, re-check f FIX (P2 ×2, P1 ×1) | branch `wp/194-fr5` | K6a is a rebase plus FR6, size L |
| 349 contests: the leader row `llvm` takes π of the unit's first opening | F4 | §3 |
| 8 contests: `SmallString` forward-declared at `MD5.h:38` inside a renamed mixed opening | F6 | disappears with H |
| `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE` spells `::llvm::BitmaskEnumDetail::…` in an owned body | inv-111 §3 B | §4 |
| `abi-breaking.h` (2 units) is generated from an owned template and read as a dependency | inv-111 §6 | §5 |

## 2. H at the fold (Decide 1)

### 2.1 One definition

- σ(u): the stay set's side of unit `u`.
- A root opening's **segments**: the ordered list `[lo, hi) → S | M` of its body after the plan. Kept or refused root: one segment, S. Renamed root with no wrap: one segment, M. With wraps: each wrap run is an S segment.
- π(m): the side of the segment that holds member `m`'s extent.
- **H:** for every member declaration `m` under an owned or rebuilt root opening (through nested openings, linkage and `export` blocks), π(m) = σ(unit(m)).

### 2.2 Rule H-F (the fold; the only place a refusal is written for H)

`FoldOptions.wraps: Unwired | Wired`, with no default: every call site says which.

```
covered(m, B) := wraps == Wired  ∧  B has a run [lo, hi) with lo ≤ m.lo ∧ m.hi ≤ hi  ∧  B is not refused
```

For every root opening `R` that the decision would rename (`AllMovers` or `Mixed`, no root-level refusal), every opening `B` of its subtree, and every direct member row `m` of `B` (merged over all observers and readings) with σ(m.key) = S: if `covered(m, B)` is false, `R` refuses.

- **Writes:** `BlockRefusal { kind: StayNotHonoured, lo: R.open_offset, hi: R.close_offset, pins: subtree_movers[R] }`. `BlockRefusalKind::StayNotHonoured = 7` (6 is reserved), `Reason::StayNotHonoured = 30` (29 is the last used; WP-194 holds 32–39). No block of `R`'s subtree has runs.
- **Pins** are the root's subtree movers across every view. They are never empty: after D-skip a `Mixed` root has a parsed mover. Staying them makes the root `AllStayers`, so the refusal cures in one round. Pins come from the members fact, never from one unit's parse (195r §2.3; the 194 re-check f P2-1 class).
- **Where:** in the per-file pass of `fold.rs`, after the dispositions and every other root refusal, before `compute_stayer_runs`. It is recorded beside any other root refusal (a site refused for two reasons says both).
- **Reads:** σ from the stay set, the members fact, the runs. Nothing from a claim: the fold has none.
- **The wrap request is the run.** A `StayerRun` in a `BlockDecision` is the fold telling the map "wrap this". So every stayer of a root that is not kept gets exactly one of {run, refusal}.
- Under `Unwired` the rule reduces to: **every `Mixed` root refuses `stay_not_honoured`.** `unplanned_refusal` cases (a) and (b) of `spec/migrate.md` §9 become unreachable in that mode (a renamed root is `AllMovers`, which has no member-level refusal).

### 2.3 D-skip (195r §2.2, adopted unchanged)

Dispositions are computed from parsed members only: 0 stayers → `AllMovers`; stayers and 0 movers → `AllStayers`, **skipped group or not**; both → `Mixed`. An unread skipped group goes where the bytes around it go and is reported `uncovered`. `has_unread_skipped_group` decides no disposition any more. This closes `ABIBreak.cpp:12` (195r P2-1) and WP-194's carried SF-E2 and F2c items. 09 §5.1 M2 and §5.2 are amended as 195r says.

### 2.4 The map: runs honoured, root atomicity, and the assertion H-M

- **Segments come from the one writer.** `plan_blocks` and the wrap routine record, with the claims they push, the segment list of each root they plan (`MigrateClaimBuilder::segments`). `World` reads segments. It never interprets an insertion claim's pieces, and it never infers π from "a `replace` at the root token": WP-194's M4 half-wrap leaves the header's name and reopens under `--to`, so that inference is wrong there.
- **RA (root atomicity).** A root's rename and all wraps of its subtree are emitted together or not at all. If the wrap routine refuses any run of the subtree in this observer, the plan holds the refusal (WP-194's reason and pins) and, for that root, no `replace`, no insertion and no segments.
- **H-M (RQ-1, kept as an error).** `plan_unit` checks H over every root with segments, walking the AST as `World::h_violations` does today, owned and rebuilt roots both. A member that straddles a segment boundary is a violation. A violation fails the map (`h_violation: broken plan`) and is counted. After H-F and RA it can only mean a members-fact gap or a wrap-routine defect. Those are findings, so they must not be turned into a refusal that quietly cures.
- A plan that holds an insertion claim and no segments for its root fails `World::build`, as today.

### 2.5 Convergence: what the wrong plans become

| Shape | Today | After A1 (`Unwired`) | After K6a (`Wired`) |
|---|---|---|---|
| `Mixed` root, stayer wrappable (H1: 93 roots) | renamed whole, silent | `refuse(stay_not_honoured)`, pins = root's movers, root kept whole next round | wrap; root renamed; H-M holds |
| `Mixed` root, wrap refused by 09 §5.3 | renamed whole | the same refusal | WP-194's refusal with its pins; RA withholds the rename |
| stayers + unread group, no parsed mover (H2) | renamed whole | `AllStayers`, kept (D-skip) | the same |
| stayer the runs do not cover (a gap) | renamed whole | refusal (nothing is covered) | `refuse(stay_not_honoured)` at the fold; counted; expected 0 |
| member the members fact lacks | renamed whole | H-M fails the map | H-M fails the map |

No row ends in a silent rename. Proof `h1`: the whole rename is ill-formed against a dependency's `legacy::K`; the wrap and the kept block both compile.

`Unwired` costs stays: the pin loop keeps whole blocks and S2/S7 cascade (195r expected `--max-pins` to stop it). Measure round 1 only in that mode; the cure is K6a. When K6a merges, production passes `Wired` and the `Unwired` variant is deleted; rule H-F does not change.

## 3. π and side for a row naming a namespace (Decide 2)

### 3.1 The rule

- A **written name** is one qualifier chain of Kiln's rows, leader to terminal (`qualifier.link()`), and is one site (R12).
- Its **anchor** is the first component, from the leader, whose found declaration is not a `Namespace`. A namespace alias is a declaration with a placement, so it is an anchor (proof `ns2`).
- **P0 is evaluated once per written name, at the anchor:** `side_found(name)` = the common π of `found(anchor)`, `Out`, or `Split`. `side_text(name)` is unchanged (S when the name starts at the root's own name or above it; else π of the lexical holder). The target view is the namespace holding `found(anchor)`, on that side. Rung 1 replaces the namespace components before the anchor.
- **A row before the anchor is `Proposal::Prefix`:** no proposal, no site, never a contest. It is still judged (KR-2 (a)) and is written only inside its name's claim.
- **A name with no anchor** ends in a namespace. Its terminal is a using-directive or alias target: class D, decided by the fold's U1/U3 decision (WP-245), which is cross-observer by construction. Any other role there is `Unclassified` (RQ-2: stop, no default).
- **The name's class:** D if its terminal row is D (declarator-id, base, specialisation target, using-declarator, directive or alias target, friend declarator); X if any component from the leader through the anchor is at an uneditable tier or in a non-owned file, or the name is not at one tier (R12); otherwise the anchor row's class. Rows after the anchor (class members, class L) do not decide. For `void legacy::C::f() {}` the anchor is `C` and the class is D.
- An anchor with nothing found gives `None` for the whole name. Nothing is guessed from the namespace.

### 3.2 Why include order cannot matter

π(d) of a non-namespace declaration is the side of its segment. Under H that equals σ(unit(d)), which the basis fixes for every observer. Whichever redeclaration lookup finds first, the side is the same. A namespace has openings on both sides, which is why it can never be asked for a side; the anchor rule never asks. Proof `ns1`: with `g` moved and `D` staying, `acme::g` and `legacy::D` are the only well-formed spellings in both include orders.

The rule is also the semantic one, not only a stable one: a qualifier is right iff the lookup it feeds finds the same declarations. It reads placements and Kiln's `found` only (RQ-3 holds).

### 3.3 What contested sites become

- The 349 become unanimous: each `llvm::X` takes X's side.
- The 8 `SmallString` sites exist only while `MD5.h`'s forward declaration breaks H. Under A1 its root is refused (π = S = σ); under K6a it is wrapped. Either way they vanish.
- Contests are compared by (outcome, side, namespace path), never by `DeclId` (ids are per unit).
- What may legitimately remain, each a counter of its own: `contested_split` (observers see different overload sets on two sides: goes to E2 by class, as designed) and `contested_side` (one entity with a declaration on each side, the C-linkage shape of 195-K §4.4). `contested_h` must be 0 once H holds.
- A contest is only meaningful on a refusal-free round; the census says which kind of round it measured.

### 3.4 `rung_floor` (K5)

Unneeded now. Its trigger was "contested proposals in shared headers"; the only ones found were a definitional gap and an H violation. K5 stays designed and unbuilt. New trigger: `contested_side > 0` on a refusal-free round after A1 + A2, or observers certifying different rungs at K7 (J2). Neither is expected.

## 4. The macro-body requalification, B shape (Decide 3)

**Shape.** A token row spelled in an owned macro's replacement list (tier 2) whose P0 is `Spell`. In LLVM this is the common macro shape, not a rarity: `::llvm::BitmaskEnumDetail::operator~`, `::llvm::llvm_unreachable_internal`, `::llvm::DebugFlag`, `llvm::Statistic`. It is not the QUAL-style macro the operator ruled on (a macro that *produces* a qualifier; that stays `crossing`).

**Until the edit exists: class X, a refusal that cures.**
- **K2** (no judge): a class X row in an owned file at an uneditable tier with P0 = `Spell` is `refuse(macro_body)` (tier 2) or `refuse(crossing)`, anchored at the outermost invocation in the expanding file (09 §11.2). P0 = `Keep` or `None` votes keep. This refusal rests on a hint, so it can over-refuse; it is counted (`m4.rq.x_refused_p0`).
- **K3:** the judge replaces the hint. E0 if the row is `Same` as written, else E2 with the same reason and pins.
- **Pins (amends 195-K §2.8 (1) for these rows).** If the name is rooted (`side_text` = S by spelling): the movers among the units of `found(r)` only. Otherwise: the holder and the found units, as written. Proof `mb1`: pinning the found units compiles; pinning the holder too does not (the moved enum loses its operators).
- Cost on LLVM: the named entities stay in `llvm` (for B: the 9 units of `BitmaskEnumDetail` the body names). Correct, with a residue.

**The edit: package K8 (new), after K3.** A tier-2 `replace` over the whole written name in the body. Every expansion's row, in every observer, votes its P0 at the body site; reduce's unanimity decides (proof `mb2`: one body, two expansions wanting two spellings, is a refusal). Two things Slip does not have and must not emulate:
- **Completeness of uses:** every use of the replaced body tokens is a recorded row of that name. A use that is stringized, pasted, dropped, or parsed in another role makes the edit `refuse(macro_body)`, cause `kiln/token-uses`. Proof `mb3`: a stringized use compiles both ways and changes a value. Record: **Kiln WP-3876 `uses_of`** (ledger row 49), the same record 193-G2 needs for a root name in a macro body.
- **A judge for a replacement-list edit:** KR-7 (§8).
- A body no observer expands gets no vote and no edit; it is reported `uncovered` in the macro audit.

A2 adds the counters that set K8's priority: distinct owned body sites with P0 = `Spell`, and the size of their pin closure.

## 5. Generated headers from owned templates (Decide 4)

**OWN-G1 (configuration).** A file the build writes from an owned input (a `configure_file` template, TableGen output, a generated `.def`) is listed `--rebuilt`. It is never left to the default class, which is read-only and silently makes S1 stayers of owned entities. The longest entry wins (`spec/edits.md` §2.1), so `--rebuilt <build>` with `--readonly <build>/_deps` is the normal form. For the corpus and K7: `--owned src/llvm --rebuilt build`. The template itself (`abi-breaking.h.cmake`) is owned text Slip does not parse: it is the user's generator patch, checked by `check-generated` (09 §10).

**OWN-G2 (the check).** Nothing is detected as generated; that stays. But for `slip migrate`, a file in none of the three lists that declares an entity under `--from` is an input error naming the file, and the survey lists such files. `--unlisted-readonly` restores the old default. This makes the S1 set a statement of the user, which is what the migration's "dependencies keep the old root" case needs.

**OWN-G3 (interim, until M4-G1 writes derived edits).** `FoldOptions.derived: Unwired | Wired`. Under `Unwired`, a unit with a declaration that is a member of a root opening *written in a rebuilt file* stays: stay reason `S1g`, fixed in every observer like S1, listed in the survey's `generated` section as "held until derived edits". A fragment included inside an owned block is not held: it moves with the block (09 §10 row 1). A reference in a rebuilt file that would need respelling is class X: `refuse(rebuilt)` with pins, by the K2 arm of §4. H-M checks rebuilt roots too (§2.4), so a mover left in an unedited generated opening cannot pass.

On lib/Support this gives the census's stay set unchanged (S1 2 becomes S1g 2: `DisableABIBreakingChecks`, `VerifyDisableABIBreakingChecks`), with the reason now true.

## 6. The path (Decide 5)

**"Plans cleanly" means, on the 141 TUs:** (C1) 0 map errors and 0 `unplanned_refusal`; (C2) `h_violation` = 0 in every round; (C3) every refusal has pins and the rounds end refusal-free within the pin budget; (C4) `contested_h` = 0 and `contested_side` = 0 on the final round; (C5) two runs identical.

### 6.1 Order

```
now ──┬─ A1  H-F + D-skip (fold)                      ─┐
      ├─ A2  names not rows (K1b)  ──► K2 (WP-249, amended, stacked on A2)
      ├─ A3  OWN-G                                     │
      ├─ WP-250 (written), WP-245 (DU-1, unblocked by WP-234)
      └─ K6a rebase of WP-194 starts ── merges after A1 ┘──► census C3
Kiln 3994 stage H + KR-1/2/3 ──► K3 ──► K4, K6b ──► K7          K8: Kiln WP-3876 + KR-7, on A2's counter
```

A1, A2, A3, WP-250 and WP-245 are parallel (disjoint files: `slip_reduce/fold.rs`; `requalify/rows.rs`; ownership, survey and the stay rules; `blocks.rs` nested loop; directives). K2 stacks on A2. K6a's rebase runs beside all of them and merges after A1 (it flips A1's mode). K3 does not gate C1–C5.

### 6.2 Numbers to check after each step

Baseline run 9 of inv-111 stands in for main until B0 is measured. "Must" is an invariant; "expect" is a prediction.

| After | Must | Expect |
|---|---|---|
| **B0**: main now (WP-234 + WP-248 merged) | errors 0 | `unplanned` 0; `h_violation` 15,258 over 260 declarations, 94 roots, 132 TUs, so **132 wrong plans**, 9 clean; contested 357 = 349 + 8. Any difference from run 9 is WP-234's real holds: record it as the new baseline |
| **A1** | `h_violation` 0; wrong plans 0; every refusal has pins; refused roots = `Mixed` roots; `ABIBreak.cpp:12` `AllStayers` | `stay_not_honoured` at 93 roots; 131 TUs refused, 10 clean (the 9 plus `ABIBreak.cpp`); `contested_h` 0; contested 349 if A2 is not in yet |
| *A1, measured 2026-12-03 (inv-A1)* | all musts pass (`h_violation` 0 is vacuous on a round with refusals: refused roots are not checked) | 94 roots, 131/10 TUs; round-1 contested 692 = 389 namespace rows (F4) + 303 redeclarations across refused and `AllMovers` roots. Pin loop `Unwired`: 4 rounds to 0 refusals, 2,390 of 2,837 units stay, contested 354 (all F4) on the refusal-free round. Contest counts are read from refusal-free rounds only (WP-253 item 6) |
| **A2** | rows total unchanged; `contested − contested_h − contested_split` = 0; `prefix` rows have no site | contested 0 after A1 (8 before it); sites ≤ 656,930; `x.body_sites` and `x.body_pins` reported for the first time |
| **A3** (`--rebuilt build`) | `unlisted_root_files` 0; block dispositions identical to before | S1 0, S1g 2; nothing else moves |
| **K2** | 0 images verify accepts and clang rejects (suite) | on LLVM, round-1 engine counts only (edits by rung, `macro_body` refusals = body sites). A judged LLVM image needs a refusal-free round, so it is measured after K6a |
| **K6a** (`Wired`) | C1, C2 in every round; RA holds; H-M over segments 0 | `stay_not_honoured` 0; wraps = runs (reported); WP-194's §5.3 refusals by reason, each cured in ≤ 2 rounds; final round 141 of 141 TUs with 0 block refusals; then C3–C5, and K2's image judged by clang and verify |
| **K3, K6b, K7** | 195-K's own | certified rounds |

## 7. Spec and design amendments

- `spec/migrate.md` §4.4: D-skip; rule H-F; `StayNotHonoured`. §5: `BlockRefusalKind` 7. §8: `Reason` 30. §9: `unplanned_refusal` (a), (b) unreachable under `Unwired`; RA and segments (K6a). §4.3: `S1g`. §10: the unlisted-file check.
- §11.2: **RQ-1 amended:** π is read from the plan's segments (the root claim and the wraps), never from the stay set; H-M fails the map. **RQ-13 (H-F):** every stayer of a root that is not kept lies in a run or the root refuses `stay_not_honoured` with its subtree movers. **RQ-15 (RA).**
- §11.3: the OPEN sentence is replaced by **RQ-14:** P0 is evaluated once per written name, at its anchor; a row naming a namespace as a qualifier component proposes nothing. **RQ-16:** an owned row at an uneditable tier whose P0 is `Spell` refuses with §4's pins until a judge answers for it.
- Counters: `m4.fold.stay_not_honoured`, `m4.fold.mixed_roots`, `m4.fold.generated_held`; `m4.rq.p0.<c>.prefix`, `m4.rq.names`, `m4.rq.contested_split`, `m4.rq.contested_side`, `m4.rq.x.body_sites`, `m4.rq.x.body_pins`, `m4.rq.x_refused_p0`.
- 09: §5.1 M2 and §5.2 (D-skip); §10 (OWN-G). 195-K: §2.2 π (segments), §2.5 (names), §2.8 (1) (rooted X rows), §6 (K6 split, K8). 195r S2 is recorded as carried by A1.
- N-D2 is unchanged: no CLI caller until K6b.

## 8. Kiln requests

**KR-7 (new; design question now, does not block C1–C5): an edit to an owned macro's replacement list.**
> Slip will want to replace a qualified name spelled in an owned macro body, at the definition: `#define EN() using ::legacy::D::operator~` → `::acme::D::operator~`. Three things are needed. (a) WP-3876 `uses_of`: for each replacement-list token, every use in every expansion with a closed disposition: parsed as row `WrittenRefId`, stringized, pasted, dropped, or parsed with no row. (b) The exact path accepts a `file_edit` whose range lies inside a `#define`'s replacement list (today D6 and `MacroExpansion` refuse it), and stage H gives a verdict to every row of every expansion of that macro. (c) `respell_admissible` answers for a name spelled wholly in one replacement list, with the closed reasons. Repros: `mb1` (the edit is right), `mb2` (two expansions want two spellings: must not be `Same` for both), `mb3` (a stringized use: must surface as a use that is no row). Slip will send the lib/Support count of such sites and the units they pin; please hold WP-3876's priority until then.

**KR-1 addition (WP-4065, P3/P4): take segments.**
> Slip's writer produces, per root opening, an ordered segment list (member range → side), and for one shape the header keeps its name while the tail is reopened under `--to` (a stayer run first in the block; the reverse for a run that is last). Can `in_place` take the segment list per opening instead of `renamed` + `wraps`? Then that shape needs no special case and Slip sends exactly what it checks H against.

**KR-2 (a) note (WP-4066), no change asked:** Slip never proposes at a namespace-naming qualifier component; its verdict must be by (namespace, side), never by which opening is found first. Please confirm stage H's text says so.

**Relied on, already filed:** WP-4083 (`FoundDecl.found` as the visible redeclaration: the anchor rule reads it for dependent rows), WP-4080 (elaborated flags, class T), #1092 `placement_admissible` (landed; K6a asks it at every insertion offset once the pin holds it).

## 9. Not verified

- **B0.** That main today shows 132 planning TUs with H > 0 is read from inv-111's run with the tie disabled, not from a run of WP-234's real holds.
- **The 93.** The number of `Mixed` roots after WP-234 is inferred (94 H roots minus the skipped-group one). The invariant to check is "refused roots = `Mixed` roots", not the figure.
- **M4 half-wraps.** That the header keeps the old name there is my reading of 09 §5.1 and WP-194's text; I did not read `wrap.rs`. If it is otherwise, segments are still the right record and the KR-1 addition shrinks.
- **RA on the 194 branch.** Re-check f says "the edit set is atomic"; I did not trace it.
- **Render cases that flip under A1.** Cases that pass today by a whole rename of a `Mixed` block will refuse. A1 lists them; each must be one whose old image was wrong or pinned as carried.
- **How the fold treats openings written in rebuilt files today,** and whether the ownership fact tells rebuilt from owned. A3 finds out; if the bit is missing the fold has the run's lists.
- **That one written name is one chain in Kiln's rows** (no fork after the namespace components). A fork is `Unclassified` by rule; A2 reports any.
- **The count of macro-body sites on lib/Support.** A2 measures it.
- **That zero contests remain.** `contested_split` may be non-zero; it is a designed refusal class, not a K5 trigger.

## 10. For the operator (3 lines)

1. Main can today produce a wrong plan for 132 of the 141 lib/Support files (things that must stay get renamed); no user can reach it, and the first package (small, in the fold) turns every one into a refusal that names its cure.
2. Wrapping the stayers (WP-194, resumed and split from the CLI wiring) is what makes lib/Support plan cleanly; it does not wait on Kiln, and each step has numbers to check.
3. Two smaller rulings: a `llvm::` qualifier is decided by what it qualifies (the 357 cross-file disagreements should go to 0), and macro bodies that spell `::llvm::…` are refused safely now, with the real edit waiting on one Kiln record.

## 11. Packages

| # | Package | Needs | Size | Owner | Trusted base |
|---|---|---|---|---|---|
| A1 | H-F at the fold + D-skip | main | M | local Opus (urgent, small, `slip_reduce`); neon if no seat | **yes**, review before merge |
| A2 | Names not rows (K1b) + census counters | WP-248 merged | S | neon (it then stacks K2 on it) | no |
| A3 | OWN-G: listing check, `S1g`, corpus harness `--rebuilt build` | main | S–M | neon | yes (the stay set), review |
| K2 | WP-249, amended: names (A2); the X arm and pins of §4 | A2 | L | neon | as its WP |
| K6a | WP-194 FR6: wraps emitted, segments, RA, H-M on segments, `placement_admissible`, `Wired` | A1; pin ≥ Kiln `ad8ddcb33` | L | neon; fix rounds ≥ 2 local | **yes** (`slip_reduce`, planner), two reviews |
| K6b | Floor check, CLI caller, N-D2 removed | K3, K6a | S | neon | yes |
| K8 | Tier-2 body respelling | K3; Kiln WP-3876 + KR-7; A2's counter | M | neon | yes |

**A1. Tests** (all permanent; fold unit tests plus the pin-loop driver):
- `h_f_mixed_root_unwired_refuses_stay_not_honoured` (inv-111 `zz_h1`: refusal, pin `legacy::use(K&)`, one round, the cured image keeps the block, clang and verify accept);
- `h_f_pins_are_subtree_movers_of_every_view` (a mover one observer sees only under `-DA`: still one round);
- `h_f_nested_opening_stayer`, `h_f_linkage_block_stayer`, `h_f_out_of_line_member_of_stayer` (w-e1), `h_f_friend_first_function` (w-e4), `h_f_forward_declaration_of_stayer` (the `MD5.h` shape), `h_f_s7_guide_tied_to_staying_primary`, `h_f_closure_holder` (`d6-closure-holder`);
- `h_f_refused_root_has_no_runs`; `h_f_wired_run_covers_no_refusal`; `h_f_wired_uncovered_stayer_refuses` (built facts);
- `d_skip_all_stayers_with_unread_group_is_kept` (inv-111 `zz_h2`), `d_skip_mixed_keeps_mixed`, `d_skip_all_movers_unchanged`, `d_skip_nested_opening`;
- flipped carried tests: `carried_to_wp_194_l7_d3_…` (the primary stays in `legacy`, the image compiles), the N-E1 half of `carried_to_wp_194_sf_e2_and_n_e1_…`, the `probe_*` whole-rename records, n-e13, n-e14, n-e8;
- `rq_world_mixed_run_unwired_is_m` and `rq_world_h_violation_fails_map` kept, folding with `Wired` and no wrap writer (the broken plan the assertion exists for);
- the list of render cases whose outcome changes.
- **Mutants:** rule off; pins = the root's direct movers; pins from one view; D-skip reverted; D-skip applied with a parsed mover; a production call site passes `Wired`; runs kept for a refused root; `covered` accepts a run of another opening.
- **LLVM:** the A1 row of §6.2.

**A2. Tests:** `rq_name_anchor_include_order` (flips `rq_row_names_namespace_include_order`: 0 contests both ways; `ns1`), `rq_name_anchor_stayer_keeps`, `rq_name_prefix_rows_have_no_site`, `rq_name_anchor_alias` (`ns2`), `rq_name_anchor_nested_namespaces`, `rq_name_anchor_class_then_member` (`legacy::C::type`: anchor `C`), `rq_name_anchor_declarator_is_d`, `rq_name_template_argument_is_its_own_name`, `rq_name_terminal_namespace_is_d`, `rq_name_anchor_none`, `rq_name_anchor_split`, `rq_contest_compares_path_and_side`, `rq_x_body_site_counters`.
- **Mutants:** anchor = the leader (the old rule); anchor = the terminal; a prefix row given a site; an alias skipped as a prefix; contests keyed by `DeclId`; the name's class taken from the terminal when it is L.
- **LLVM:** the A2 row.

**A3. Tests:** `own_g_unlisted_file_declaring_under_root_is_input_error`, `_unlisted_readonly_flag_restores`, `_listed_readonly_is_s1`, `own_g_rebuilt_opening_units_stay_s1g` (the `abi-breaking.h` shape: image unchanged, verify accepts, guard RB quiet), `own_g_rebuilt_fragment_in_owned_block_moves`, `own_g_h_m_checks_rebuilt_roots`, `own_g_longest_entry_readonly_inside_rebuilt`.
- **Mutants:** `S1g` applied to fragments; `S1g` off; the check skips files under the database's directory; H-M skips rebuilt roots.

**K2 additions. Tests:** `rq_x_macro_body_rooted_refuses_pins_found_only` (`mb1`: one round, the cured image compiles), `rq_x_macro_body_relative_pins_holder_and_found`, `rq_x_macro_body_keeps_when_found_stays`, `rq_x_macro_invoked_outside_root`, `rq_x_two_expansions_disagree` (`mb2`), `rq_x_rebuilt_reference_refuses_rebuilt`.
- **Mutants:** an X row with P0 = `Spell` emits nothing; the holder pinned for a rooted name.

**K6a. Tests:** WP-194's own list and FR6 items (FIXP1 variants p1ra–p1rc in one round, the two `pin none` dead ends converge, q2f and q2g `#embed`); `rq_world_segments_wrap_run_is_s`, `_half_wrap_first`, `_half_wrap_last`, `_nested_chain`, `_member_straddles_fails`; `ra_refused_wrap_withholds_the_root_rename`; `h_m_holds_on_every_wrap_case` (the driver asserts 0 for every `relocate_wraps*` case); `rq_placement_<reason>` per `PlacementReason`; `wp194_world_*` un-ignored; `rq_world_insertion_without_segments_fails_build`.
- **Mutants:** segments built from the stay set; RA off; a half-wrap read as a renamed root; H-M skips nested openings; `Unwired` left at a production call site; WP-194's six.
- **LLVM:** the K6a row. **Stop:** trigger (b) or (d) of the Fable revisit rule applies to FR6 as HANDOFF already says.

**K8. Tests:** `mb1`–`mb3` as cases; one per `uses_of` disposition; a body no observer expands. **Mutants:** a stringized use ignored; unanimity over observers but not over expansions.
