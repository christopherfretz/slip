# Design 253r: P0 when lookup reached the name through a namespace step: the route walk, `reroot`, aliases as steps, the contest key (Fable, 2026-12-03 03:03 ET)

Read: the brief; 195-K whole; 195-Ka whole; `spec/migrate.md` §11, §2.2 kind 7, §4.3 S4, §2.2 WJ2 on `origin/wp/253-p0-per-name` (`d23bd18d5`); `requalify/rows.rs`, `mod.rs` on that branch; WP-253, WP-245; `.build/review-253/findings.md` and its clang sources; design 09 §7 (U1, U2, U3, M6); Kiln `origin/main` `f132b8581` (`spec/ast.md` §18.7.3, §18.16) and the WP-4142 checkpoint `ext/wp-4142` `fd06a8525` (`RouteKind::Qualified`, `QualStep`, `qual_steps`, `using_directive_scopes`; routes not populated).

Ran: 13 clang++-19 proof sets, `docs/design/notes/253r-cxx/` (`sh run.sh` rewrites `RESULTS.txt`), plus the reviewer's four in `review-probes/253` (clang sources kept in the coordinator workspace). Built nothing; ran no Slip or Kiln code. What I say about Kiln's answers is read from its spec text (§9).

## 0. Decisions

1. **The hole is one sentence of 195-Ka, not only RQ-3.** §3.1 says a namespace "can never be asked for a side". True, but a qualified lookup in a namespace still *reads declarations from one of its two views*: the found declaration, a using-shadow, a using-directive, a namespace alias. Each has a placement. P0 read the last one only (the found declaration) and only at the anchor. F1, F4 and F6 are that one defect seen three ways.
2. **The rule: the route walk W (§2).** P0 follows the declarations Kiln recorded on the route of *every* component of the written name, leader to anchor, and checks one thing per declaration: is it on the side the spelling reaches it from. `Keep` if the walk is alive as written; `Reroot` (new outcome) if it is alive with the root's own name respelled; otherwise the direct spelling `Spell(side, view)` of the anchor's found declaration, as today.
3. **`spell_m` for a rooted name targets the written prefix's new home**, not the found namespace: only the root component changes (`legacy::f` → `acme::f`, `legacy::a::f` → `acme::a::f`). This is 195-K's rung 1, now an outcome of its own because it is only right when the walk says so (proof `p4`: reroot is ill-formed there, the direct spelling is right). The found namespace is the target only in the fallback.
4. **RQ-3 is replaced** (§2.6). P0 may read a using-directive and an alias *as declarations with a placement on a route Kiln recorded*. It still computes no lookup set and decides no visibility, hiding or overload. A route it cannot see is `unseen`, never `keep`.
5. **A namespace alias is a step, not an anchor** (amends 195-Ka §3.1 and RQ-14). It has a placement (so it is read, proof `p11`) and it redirects to a namespace view (so what follows it must be checked, F6). F6 needs no refusal and is neither the fold's job nor a counter: design 09 U3 already gives the answer (alias keeps the stayers' view, a use of a mover through it is respelled in full), and the walk produces exactly that (proof `p7`).
6. **The contest key is the bytes an observer would write** (§3): `keep`, `reroot`, or `spell_<side>` plus the namespace path *without inline and unnamed components*. F4's two units both say `reroot`: no contest. A real disagreement (proof `p13`) is still contested, and falls in `contested_split`, whose definition moves from "found declarations on two sides" to "demanded sides differ".
7. **Unqualified names have the same hole; the code never reads `udir`** (§4). Today the fold's S4 `ord_udir` holds and WJ2 ties cover the innermost directive, so P0's blindness is masked, not absent. The walk covers `Ordinary` routes too.
8. **Kiln WP-4142 is confirmed, with four additions and two confirmations** (§5). None changes the wire shape of the checkpoint.
9. **Order: WP-253 merges first, failing closed** (§7). K1 writes no claim, so `unseen` costs nothing but a counter. FR1 lands everything that needs no new record (the walk machine, aliases, `reroot`, the key, `unseen` for any directive link). A small package 253b turns `unseen` into walked routes when the pin holds WP-4142.

## 1. The evidence

| Proof | Shape | Result |
|---|---|---|
| review `udir_*` (F1) | `legacy::f(1)`; directive to `x` in a moving opening, a dependency's directive to `y` (`f(long)`) stays | keep: binds `y::f(long)` silently. `acme::f(1)`: binds `x::f(int)` |
| review `udir2_*` (F1) | `legacy::a::f()`, `a` is `x::a` through the moving directive | keep: ill-formed. `acme::a::f()`: ok |
| `p2` | path of two directives, the first in a moving opening | keep: wrong value. `acme::f`: ok |
| `p4` | a **read-only** directive `using namespace det;` in `legacy`; `det::f(int)` is owned and moves, a dependency's `det::f(long)` stays | keep: binds `f(long)`. **`acme::f`: ill-formed.** `acme::det::f`: ok |
| `p5` | first hop is a staying directive, found is outside the root, other members of `legacy` move | keep: ok. `acme::f`: ill-formed |
| `p6` | found directly in a moving opening; a dependency's directive behind it | keep: binds through the directive, wrong value. `acme::f`: ok |
| `p7` (F6) | `namespace NA = legacy::a;`, `ka` stays, `ga` moves | alias unchanged, `NA::ka()`, `acme::a::ga()`: ok |
| `p8` | unqualified `f(1)`, holder moves, directive in a staying opening of the root, found outside the root | keep: binds `::f(long)`. `x::f(1)`: ok |
| `p9` | the mirror: holder stays, directive moves | keep: wrong value. `x::f(1)`: ok |
| `p10` | F4's unqualified twin: staying code names a mover in a per-unit inline namespace | `acme::f`: ok in both units. `acme::v1::f`: ill-formed under `-DUSE_V2` |
| `p11` | `legacy::L::g()`, alias `L = a` (relative) in a moving opening | `acme::L::g()`: ok |
| `p12` | prefix component `a` reached through a staying directive; the anchor moves | keep: ill-formed. `acme::det::a::f()`: ok |
| `p13` | `legacy::f()` in a shared header; `v1` owned and moved, `v2` a dependency's | no one spelling compiles in both units: a true contest |

## 2. The rule (Decide 1)

### 2.1 Terms

- **Component.** A row of the written name's chain. Its **lookup** is unqualified (the leader), global (`::` before the leader), in a namespace (the component before it denotes a namespace, by name or by alias), or in a class or enumeration. Only the first three are walked.
- **Anchor (RQ-14, amended).** The first component, from the leader, whose found declarations are neither all `Namespace` nor all `NamespaceAlias`. Components before it are prefix rows (`Proposal::Prefix`), aliases included. Tail rows are unchanged. A name with no anchor ends in a namespace or an alias (a directive's or an alias's target).
- **Selected routes of a component.** The routes of the declarations the row selected (Kiln §5 K-a); for a row that selected nothing (a dependent row, a found set), every route. A component with no route set uses its recorded declaration (`found`, else `entity`) with Kiln's first directive path (`Ast::udir_path`, `udir_path_status`).
- **Step.** `Inline(n)`: transparent. `Udir(d)` with `d` an implicit directive of an unnamed namespace: transparent (the unnamed namespace has openings on both sides like any other; its found member decides). `Udir(d)` otherwise: a declaration with a placement.
- **`denotes(d)`** for a using-directive or alias `d` whose target is under the root: the side on which the walk of `d`'s own target name ends, as that name will stand in the image. Until WP-245 gives the fold's U1/U3 decisions that is *as written*: `S` when the target name passes through the root's own name, else the side the walk reaches (for the common relative target, π(`d`)). `d`'s target name is the name whose rows `d` holds (`enclosing == d`, Kiln §18.3). Memoised; a target with no rows (a splice operand) or a cycle is `unseen`.

### 2.2 The walk W

`W(name, root_side) → Alive(used_root) | Dead | Unseen`, with `root_side ∈ {S, M}`. State: `cur ∈ {Out, S, M}`.

```
cur := Out if the leader follows `::`, else π(holder)
for each component c, leader through anchor:
    if c's route is not complete, or its directive path is FailClosed      → Unseen
    for each selected route of c (each must hold; cur is restored between routes
                                  and all must leave the same cur, else Dead):
        for each step:
            Inline, implicit unnamed directive                             → nothing
            Udir(d):   need(π(d));  cur := Out if d's nominee is outside the root, else denotes(d)
        f := the route's found declaration
        f is the root namespace:        cur := root_side;  used_root := true
        f is any other namespace:       nothing
        f is a namespace alias:         need(π(f));  cur := Out if its target is outside the root, else denotes(f)
        otherwise (c is the anchor):    need(π(f))
need(p):  alive iff p == Out or p == cur;  else Dead
```

- A namespace is never asked for a side (RQ-14 stands). Its view is `cur`, carried from the root's name, the holder, or a directive's or alias's `denotes`.
- `need` is the only test. It reads π of a declaration Kiln put on the route. It never asks what else the view holds.
- A name with no anchor is walked the same way to its last component; it has no final `need`.
- W is a pure function of hand-buildable events (`need`, `enter`, `root`), so it is unit-tested without a parse.

### 2.3 P0 from the walk

| # | Premise | Outcome | Edit (K2) |
|---|---|---|---|
| 1 | some walked component is `Unseen` | `unseen` | none; K2 refuses (§2.5) |
| 2 | `W(name, S)` is alive | `keep` | none |
| 3 | else `W(name, M)` is alive and used the root | `reroot` | rung 1: the root's own components replaced by `--to`; nothing else of the name changes |
| 4 | else, the anchor's selected found declarations have one side `s` and one view `V` (`V` not under the root when `s` is `Out`) | `spell_<s> V` | the name from its leader up to the anchor replaced by the full path of `V` on side `s`; inline and unnamed components not written (195-K §2.5 rungs 2–3) |
| 5 | else | `split`, `view_split` or `none`, as today | none; K2 refuses or holds |

`spell_out` is new as a reachable outcome (proofs `p8`, `p9`: the direct name of a declaration outside the root). A name with no anchor reaches rows 1–3 only when its walk has a `need` (an alias or a directive on the way); otherwise it stays `Prefix` and the fold decides it. In row 5 it is `none`.

### 2.4 The brief's combinations, read off the walk

For a rooted name `legacy::…::x` (text side `S`); "first hop" is the first declaration with a placement on the route from the written namespace N (the found declaration, a using-shadow, a directive, an alias):

| First hop in N | Rest of the route | Outcome | Proof |
|---|---|---|---|
| stays (read-only or staying opening) | alive as written | `keep`, whatever else of N moves, and wherever the found declaration lives | `p5` |
| moves (owned, moving opening) | alive | `reroot`: N is entered on its new side, whether the found declaration is outside the root (F1), moves, or is reached by more directives (`p2`) | F1, `p2`, `p6`, `p11` |
| stays | a later hop is on the other side of what the directive or alias before it denotes (a read-only directive nominating a namespace whose member moves) | `spell_<π(found)> view(found)`: the direct name | `p4`, `p12`, `p7` |
| moves | the same | the same | — |
| two selected declarations demand two sides | — | `split` | — |

For a name that is not rooted the start is π(holder) and row 3 of §2.3 is never reached: `keep` or the direct spelling.

"N moving or staying" is not an input: N has both views. The inputs are the placements of the hops.

### 2.5 When the answer is a refusal, and the pins

A refusal is the only answer in exactly these cases (K2 writes them; K1 counts them):

- **Class X with P0 ≠ `keep`** (macro body, read-only or rebuilt file): `refuse(macro_body | crossing | not_owned | rebuilt)` as 195-Ka §4.
- **`unseen`** at any class: `refuse(route_unseen)`, cause `kiln/qual-route` (new reason; one ledger line until 253b).
- **`split`, `view_split`, `none`**: as today.

**Pins (amends 195-Ka §4, adds one set).** The movers among: the units of the anchor's found declarations; **the units of every hop of the walk whose π is `M`** (a directive or alias is content-keyed: it pins by an `unkeyed` entry at its span, which pins its root, as kind 7 does today); the holder's unit when the name is not rooted. With all of them staying, every `need` is `S` or `Out` against a text side of `S`, so the name is `keep` next round: the refusal cures. For `unseen` the pin is the innermost directive link Kiln gives plus the found units; it may not cure, and then it refuses again (never a wrong image).

### 2.6 Normative rules (replace and amend §11)

- **RQ-3 (replaced).** P0 reads placements (π); the declarations on Kiln's recorded route of each walked component (the found declaration, using-shadows, using-directives, namespace aliases); and the written form of a directive's or alias's target. It computes no lookup set, decides for no declaration off the recorded route whether it is visible or hides another, and reads no overload. A reviewer who finds W reading a scope's contents, a declaration order or a candidate set reports emulation.
- **RQ-14 (amended).** The anchor is the first component that names neither a namespace nor a namespace alias. The claim site is still the anchor's whole written name; the outcome is the name's.
- **RQ-15 (new).** P0 is §2.3 over W of §2.2. A component's placement is read on every component from the leader through the anchor, not at the anchor alone.
- **RQ-16 (new).** A route that is not complete is `unseen`. `unseen` is never `keep`, never an edit, and is refused by K2.
- **RQ-17 (new).** `reroot` changes only the root's own components. `spell` writes the path of the view holding the *found* declaration. No outcome writes the path of a namespace the name was merely looked up in.
- **RQ-18 (new, §3).** Contests compare the bytes an observer would write.

What stays the judge's (195-K §1.3, unchanged): what else the new view holds. `acme::f` in F1 drops the loser `y::f(long)` from the candidate set and could meet a resident `acme::f`; W says nothing about either. Removing losers cannot change a winner; an arrival can, and only a parse of the image sees it.

**The WP-245 hook.** When the fold's U1/U3 decisions are readable, `denotes(d)` returns the decided view (a set of sides for a paired directive; `need` then tests membership and narrows). Nothing else in §2 changes. This is where a retargeted `using namespace llvm;` turns thousands of `spell_m` into `keep`.

**Not changed.** A holder that is a qualified definition at file scope (`void legacy::C::m() { f(); }`) still starts at `Out` and so over-proposes `spell`, as on main. It is a hint the judge corrects; fixing the start side belongs with class D declarator names in K2.

## 3. The contest key (Decide 2)

- **RQ-18 / C-1.** Two observers agree at a site iff they would write the same bytes there. The key is: `keep`; `reroot`; `spell_<side> <path>` where `<path>` is the view's namespace path **with inline and unnamed components removed**; `split`; `view_split`; `none`; `unseen`.
- **Why the elided path is exact, not lossy.** The bytes written at a site are a function of (the site's text, the side, the elided path): which inline components appear is decided by what the row wrote (195-K §2.5, R4), and the site's text is the same for every observer. `reroot` has no path at all for the same reason: its bytes are a function of the text and the rule.
- **Why agreeing bytes are enough.** Each observer's judge certifies its own image; reduce needs the claims to be equal, not the found declarations (195-K §2.7). Two units that find `v1::f` and `v2::f` and both write `acme::f` are both right (`p10`).
- **F4 after the rule:** both units `reroot`. Not shared-contested. `rq_contest_inline_namespace_per_unit` expects `contested` 0.
- **A real disagreement still is one** (`p13`): one unit `keep`, the other `reroot`.
- **Kinds.** `contested_refused`, `contested_h`, `contested_side` unchanged. New kind before `contested_side`: `contested_unseen` (some observer's outcome is `unseen`). `contested_split` is redefined: over every observer, the sides its walk demanded (`π` of each `need` that is `S` or `M`) are not one side. That covers the old meaning (found declarations on two sides) and the hop cases (`p13`, and F1 seen by two units with different directives).
- **A2 invariant:** `contested − contested_refused − contested_h − contested_unseen − contested_split = 0`, measured on a round with `refused_tus = 0` **and `unplanned_waived = 0`** (F5).

## 4. Unqualified names (Decide 4)

- **The code does not read `udir`.** `rows.rs` takes `routes[i].found` only (`found_decls`); `RouteKind::Ordinary { udir }` appears only in test builders. For a row without a route set it never asks `using_directive`.
- **So the same hole exists** (`p8`, `p9`): found outside the root, through a directive under the root on the other side from the holder, is `keep` today.
- **Why it has not shown.** The fold already keeps holder and directive together: kind 7 `ord_udir(D)` needs σ(found) = σ(D) = σ(holder) for call rows, and WJ2 ties a user to "the using-directive ordinary lookup took" for the others. Both read the innermost link only; the outer links are the N-3 / DU class (ledger row 92, WP-245).
- **Decision.** W walks `Ordinary` routes and the first-path record exactly as it walks `Qualified` ones (§2.2 makes no difference between them after the start). P0 then no longer rests on a hold being there. A dead walk on an unqualified name whose hops the fold should have tied is counted `m4.rq.hold_gap_udir` (expected 0 once WP-245 holds whole paths); its outcome is still the direct spelling.
- The fixtures for `p8`/`p9` cannot come from a fold basis today (the hold makes the holder stay): they are pinned on a hand-built world, and flipped to parsed fixtures if WP-245 ever lets such a basis exist.

## 5. The Kiln record (Decide 5)

**Confirmed as built on `ext/wp-4142` `fd06a8525`:** `RouteKind::Qualified { ns, path }`; `QualStep::{Udir(DeclId), Inline(DeclId)}`; `Ast::qual_steps(&Route)`; alias-qualified lookups start at the target with the alias left in the qualifier row; one route (first verified path) per found declaration; every namespace-qualified component and the terminal; class-qualified components out of scope; `Unknown paths make the set incomplete`. One path per found declaration is enough: W needs a sufficient route, not all of them.

`Ast::using_directive_scopes` is not used by this design (W needs the directive's placement, which is Slip's π, and its nominee, which is `using_target`). Harmless; keep or drop.

**To relay, field by field:**

- **K-a (needed). Which routes are the selected declaration's.** C2 puts every found declaration of an overload set in a `Qualified` set. In F1 that is `x::f(int)` (through the moving directive) and the loser `y::f(long)` (through the staying one); read as one set they demand two sides and the answer would be `split`, where `acme::f` is right. Shape (yours to change): `WrittenRefs::route_selected(id: WrittenRefId, route: &Route) -> bool`, true for the routes whose `found` is the declaration overload resolution or the lookup selected (the shadow when there is one); false for every route of a row that selected nothing (a dependent row, an ambiguous set). Same for `spec_`/`subst_` rows. Test: the F1 repro has two routes, one selected.
- **K-b (needed). The global qualifier.** `::f` and `::a::f`: the leader's row gets `Qualified { ns: <the translation unit declaration>, path }`, with directive steps when a file-scope `using namespace legacy;` made it visible. Test: `namespace legacy { int f(); } using namespace legacy; int u() { return ::f(); }` gives one `Udir` step.
- **K-c (needed). One accessor for `Ordinary` routes.** The checkpoint says directive-only ordinary routes keep using `udir` and `path` appears only when an inline step is involved. Ask: `qual_steps(&Route)` on an `Ordinary` route returns the whole ordered step list in every case (the `udir` directives as `Udir` steps when there is no inline step). `udir` stays as it is. Otherwise every client merges two encodings.
- **K-d (needed). The unnamed namespace's implicit directive** is recorded as a step that a client can tell from a written directive without reading names: either `Udir(d)` with `d` carrying `DeclFlags::IMPLICIT` (say so in §18.16.4), or its own `QualStep::Unnamed(ns)`. Test: `namespace legacy { namespace { int f(); } } … legacy::f()`.
- **K-e (confirm). Presence.** Invariant P of §18.16.1 extends to the new scope: every namespace-qualified component whose lookup found something has a route set, so `NotInScope` on such a row is a Kiln defect and `Incomplete` means unknown. Slip treats both as `unseen`.
- **K-f (confirm). Dependent rows.** A namespace-qualified dependent name (`legacy::f(t)` in a template) carries one `Qualified` route per member of its definition found set, with `route_selected` false for all.
- **Not asked:** all paths per declaration; the inhabiting scope; class-qualified components; `Ordinary` route sets for non-function names (the first-path record `Ast::udir_path` / `udir_path_status` of WP-4004 is enough there, with the row's `found`).

No fix-up in Slip while these are open: without K-a, 253b treats a `Qualified` set with more than one found declaration as `unseen`; without K-c it reads `udir` when `path` is empty, as a ledgered row; without K-d an unnamed step is `unseen`.

## 6. Tests (Decide 6)

Every parsed fixture carries its clang 19 status (the proof named). All are permanent, none `zz`.

**FR1 (WP-253, today's pin):**

| Test | Shape | Expected |
|---|---|---|
| `rq_walk_keep_reroot_spell` | hand-built events: every row of §2.3 and §2.4 | the table |
| `rq_walk_need_out_always_alive`, `rq_walk_two_routes_must_agree` | hand-built | alive; `Dead` |
| `rq_name_anchor_found_through_qualified_using_directive` | F1, both shapes (review `udir`, `udir2`) | `unseen` at FR1 (not `keep`); `reroot` after 253b |
| `rq_route_direct_hides_directive_reroot` | `p6` (found directly, a staying directive behind it) | `reroot` |
| `rq_alias_split_target_respells_mover` | F6 / `p7` | `NA::ka` `keep`; `NA::ga` `spell_m legacy::a`; the alias row `Prefix` |
| `rq_alias_in_moving_opening_reroots` | `p11` | `reroot`; with the alias target rooted (`L = ::legacy::a`, `a`'s member moving) `spell_m legacy::a` |
| `rq_alias_block_scope_tail_mover` | `namespace D = legacy::a;` in a function, `D::ga` | `spell_m legacy::a`, class N (not L) |
| `rq_name_anchor_alias` (changed) | the three positions the review checked | leader: `keep` at `f`; middle: `reroot`; terminal `namespace Q = legacy::L`: `reroot`, class D |
| `rq_contest_inline_namespace_per_unit` | F4 (review `inl`) | both `reroot`, `contested` 0 |
| `rq_contest_inline_namespace_unqualified` | `p10` | both `spell_m legacy`, `contested` 0 |
| `rq_contest_inline_namespace_true_split` | `p13` | `keep` vs `reroot`, `contested_split` 1 |
| `rq_contest_key_elides_inline_and_unnamed` | hand-built views | equal keys |
| `rq_unqualified_udir_other_side_is_unseen` | a row whose `using_directive` is under the root on the other side from its holder (hand-built world) | `unseen` |
| ordinary fixes | `rq_contested_refused_through_linkage_block` (F2), `rq_x_body_site_readonly_macro_is_none` (O1), `rq_found_refused_any_of_two` (O2), `rq_row_class_d_base_anchor_earlier`, `_spec_target_anchor_earlier` (O3), `rq_waived_root_contest_not_refusal_free` (F5) | as the review says |

**253b (pin with WP-4142):**

| Test | Proof | Expected |
|---|---|---|
| `rq_route_udir_first_hop_moves_reroot` | F1 shape 1 | `reroot` |
| `rq_route_udir_prefix_component_reroot` | F1 shape 2 | `reroot` |
| `rq_route_selected_only` | F1 shape 1's loser route | `reroot`, not `split` |
| `rq_route_udir_path_of_two_reroot` | `p2` | `reroot` |
| `rq_route_udir_readonly_nominates_owned_direct` | `p4` | `spell_m legacy::det` |
| `rq_route_udir_first_hop_stays_keep` | `p5` | `keep` |
| `rq_route_prefix_through_staying_directive_direct` | `p12` | `spell_m legacy::det::a` |
| `rq_route_inline_step_transparent` | F4 with the route populated | `reroot` |
| `rq_route_unnamed_namespace_step_transparent` | `legacy::f` found in `legacy::{unnamed}`, moving | `reroot` |
| `rq_route_global_qualifier_through_directive` | K-b's repro, `f` moving | `spell_m legacy` |
| `rq_route_unqualified_udir_stays_holder_moves`, `_moves_holder_stays` | `p8`, `p9` (hand-built world) | `spell_out x` |
| `rq_route_incomplete_is_unseen`, `rq_route_cycle_is_first_path` | hand-built; Kiln's cycle test | `unseen`; walked |

**Mutants that must die** (each with the test that kills it):

| Mutant | Killed by |
|---|---|
| W1 `need` not asked for a `Udir` step | `rq_route_udir_first_hop_moves_reroot` |
| W2 only the anchor's component walked | `rq_route_udir_prefix_component_reroot` |
| W3 every route read, not the selected | `rq_route_selected_only` |
| W4 `reroot` as soon as the first hop is `M` (rest of the route not walked) | `rq_route_udir_readonly_nominates_owned_direct` |
| W5 an alias does not reset `cur` (no `denotes`) | `rq_alias_split_target_respells_mover` |
| W6 `denotes` is always `S` | `rq_alias_in_moving_opening_reroots` |
| W7 an alias is an anchor again | `rq_alias_block_scope_tail_mover` |
| W8 `unseen` read as `keep` | `rq_name_anchor_found_through_qualified_using_directive`, `rq_route_incomplete_is_unseen` |
| W9 the key keeps inline components | `rq_contest_inline_namespace_unqualified` |
| W10 an unnamed step is a sided hop | `rq_route_unnamed_namespace_step_transparent` |
| W11 `need(Out)` is dead when `cur` is a side | `rq_walk_need_out_always_alive`, `rq_route_udir_first_hop_stays_keep` |
| W12 `spell` targets the lookup namespace N, not the found view | `rq_route_udir_readonly_nominates_owned_direct` |
| O1–O3 (review F3) | the ordinary-fix tests above |

## 7. Order (Decide 7)

**WP-253 does not wait.** K1 writes no claim, so failing closed is free of product risk, and A2's gain (349 of 357 contests) lands now.

- **FR1 (WP-253, neon; bug class: "a declaration on the route whose placement P0 does not read").** On today's pin (`ad39b2f43`):
  1. W, `denotes`, the amended anchor, outcomes `reroot` and `unseen`, the key of §3, the kinds and the invariant.
  2. Events come from what the pin has: the found declaration, aliases, the root's name. **Any walked component whose `using_directive(id)` is set (Kiln §18.7.3 covers qualified namespace lookup) is `unseen`** when its lookup is qualified or global; when unqualified, when the link is under the root on a side other than the holder's. An implicit unnamed link is not one. This reads one record and assumes nothing about the path's length.
  3. F2, F3, F5; spec §11.1–§11.3 rewritten to §2–§3 here; counters `m4.rq.p0.<c>.reroot`, `.unseen`, `.spell_out`, `m4.rq.contested_unseen`, `m4.rq.hold_gap_udir`.
  4. Census re-run on `lib/Support`. **Stop and report, do not tune,** if `unseen` exceeds 0.5 % of names or `contested_unseen` is not 0: that sets 253b's urgency, nothing else.
- **WP-249 (K2), carried:** `unseen` → `refuse(route_unseen)` with §2.5's pins; `reroot` → rung 1; `spell` never at rung 1; `spell_out` admitted like any full path.
- **253b (new, S, after the pin holds WP-4142 with K-a…K-d):** events from `Qualified` and `Ordinary` routes and the first-path record; `unseen` shrinks to incomplete routes; the F1 test flips to `reroot`; the 253b tests and mutants; the `route_unseen` ledger line closes. The pin move is its own mechanical package first (WP-233 template).
- **WP-245** then supplies `denotes` from the fold (§2.6 hook). No rule here changes.

## 8. For the operator

1. The review's wrong answer came from P0 looking only at where the found declaration lives. A qualified name also depends on every using-directive and alias it was found through, and those sit in openings that move or stay.
2. The fix is one small walk over the declarations Kiln recorded on the way, comparing placements. Slip still does no lookup of its own; Kiln's parse of the edited file remains the judge.
3. WP-253 can merge now: where Slip cannot yet see the route it says "unseen" and refuses, instead of "keep".
4. Kiln's new record (WP-4142) is the right one. Four small additions are listed for it; the largest is marking which route belongs to the function the call actually selected.
5. The alias case needs no new refusal: the 09 design already says what to write, and the walk now produces it.

## 9. Not verified

- **Kiln's answers.** WP-4142's routes are not populated at `fd06a8525`; every statement about what a `Qualified` route holds is its spec text. That `using_directive(id)` is set on a *prefix namespace component* found through a directive in a qualified lookup (F1 shape 2 at FR1) is read from §18.7.3 ("or a qualified namespace lookup"), not run: FR1's F1 test is the check, and if the link is absent there the shape stays `keep` at FR1 and must be reported to Kiln at once (it is then a silent case until 253b).
- **`enclosing == d` for a directive's and an alias's target rows** is Kiln §18.3's holder table (WP-3901 and stage 3); the index `denotes` needs is one scan of the rows. Not traced in `slip_kiln`.
- **The `unseen` rate on LLVM** is a guess (small: qualified lookup through a written directive is rare; libstdc++ and libc++ use inline namespaces). FR1's census measures it.
- **That removing losing candidates never changes a winner** is the usual overload argument (a best viable function stays best in a subset holding it); it is why K-a is safe to rely on, and the judge covers the converse.
- **`p8`/`p9` on a real basis:** I assert the fold's holds make them unreachable today; I did not build a basis to check.
- **The 0.5 % stop threshold** is my choice.

## Errata (coordinator, 2026-12-03, from WP-253 fix round 1)
- **§6 `rq_name_anchor_alias`, leader position:** `NA::f()` with a file-scope `namespace NA = legacy;` follows §2.1–§2.2: `spell_m legacy` at `f`, not `keep`. A kept `NA::f()` is right only if the fold also retargets `NA` (WP-245); `acme::f()` is right either way.
- **§3, `contested_split`:** for contest classification only, `Out` counts as a demanded side, so an `Out`-vs-`M` contest is `contested_split` (the "covers the old meaning" intent). No contest is of no kind. Test `rq_contest_out_vs_m_is_split`.
- **§4, `m4.rq.hold_gap_udir`:** reachable on a parsed unit when the holder is a file-scope function (no hold can tie it); counted and tested.
