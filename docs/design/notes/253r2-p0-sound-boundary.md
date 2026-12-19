# Design 253r2: what P0 may decide, on which Kiln records, and what it refuses (Fable, 2026-12-03 05:10 ET)

Amended by 253r3 (`253r3-written-names-only.md`): §2.2 lines `t := Out if…` and `cur := Out if its target…`, §2.4's last bullet and the `Disagree` death are replaced.

Second revisit of WP-253's route walk. It amends design 253r (`docs/design/notes/253r-p0-through-namespace-steps.md` with errata `bac3d9cde`); where the two differ, this note wins. Everything of 253r that is not named here stands.

Read: the brief; 253r whole and its proofs; `rows.rs`, `mod.rs`, `world.rs` and `spec/migrate.md` §11.1–§11.3 at `8cfcb41e5`; WP-253 "Fix round 1"; both review findings and the r1 probes and clang sources; Kiln `origin/main` `0873055eb` (`written_refs.rs`, WP-4004) and `ext/wp-4142` `80dcf7dbd` (`spec/ast.md` §18.7.3, §18.16; `QualStep`, `qual_steps`, `route_selected`, `ROUTES_AMBIGUOUS`).

Ran: 12 clang++-19 proof sets in `cxx/` (`sh run.sh` rewrites `RESULTS.txt`). Built nothing; ran no Slip or Kiln code. What I say about Kiln's answers is its spec text (§10).

## 0. Decisions

1. **The general rule is necessary and not enough.** "A route component without a complete Kiln record is `unseen`" would not have stopped WA-1 or WA-2, and it does not stop three more wrong answers I found while checking it (§1: `un`, `sh`/`sv`, `t2`/`qp`). Four conditions replace it (§2): the record must itself say it is whole (C1); P0 walks the image only through declarations that stand there byte for byte as written (C2); a namespace-denoting result reached from a moving view needs every route, not one (C3); a using-directive that crosses sides moves the scope its names appear in, so an unqualified name through it is dead (C4).
2. **No walk ships on today's pin, and none on a WP-4004-only pin. WP-259 is folded into fix round 2, which is built once on the pin that holds WP-4142** (§5). On today's pin a sound walk makes every non-call name found through any using-directive `unseen`, which on LLVM is most type names in a `.cpp` file. A third hand-bridged reader is the thing that failed twice.
3. **`denotes` reads only a target that is alive as written** (§3). A dead or unseen target walk is `unseen`, through the root or not. The `Root → S` arm is deleted. P0 never reasons through an edit it proposes itself; retargeting is the fold's (WP-245 hook), in one place.
4. **Contest kinds are total by construction** (§4): one new last kind, `contested_view`, whose predicate is the complement of `contested_split`'s. The sum of the kinds equals `contested` as an identity, on every round, with an exhaustive test.
5. **One Kiln record is still missing and is on the migration's critical path: K-g, route sets for unqualified names that denote a namespace** (§6). Until it is on the pin, an unqualified namespace name under the root, looked up from moving code (`sys::fs::x` inside `namespace llvm {`), is `unseen`. Send it now. With K-g's shape Slip's flip is tests only.
6. **Two rules of 253r §2.2 were unsound as written for the 253b pin** and are corrected here before anyone builds them: a directive step's `denotes` without the scope rule (C4, proofs `sh`, `sv`: silent rebinds), and "the selected route" for step components (C3).

## 1. The evidence

All in `cxx/`; `RESULTS.txt` holds clang 19's answers. "Keep" means the image with the name unedited.

| Proof | Shape | Result |
|---|---|---|
| `g3`, `g4` (review r1, WA-1) | variable and type through `legacy → A2 → x`; the `legacy` directive and the holder on different sides | keep: ill-formed. `x::v`, `x::T`: ok |
| `un` (new, WA-1's class on today's pin) | `x { namespace { int v; } }`; `legacy { using namespace x; }` stays; the holder moves. The innermost link is the unnamed namespace's implicit directive, which FR1 reads as "no link" | keep: ill-formed. `x::v`: ok |
| `a1`, `a1b` (review r1, WA-2) | alias of a moving alias, outside and inside the root | every kept or rerooted form: ill-formed. `legacy::a::ga()`: ok |
| `sh` (new) | a directive in a **moving** opening whose target is spelled through the root (`using namespace ::legacy::det;`, so it nominates the staying view); unqualified `f(1L)`; a mover `legacy::f(int)` | pre: binds `det::f(long)` (2). keep: **binds `acme::f(int)` (1), silently**. `legacy::det::f(1L)`: 2 |
| `sv` (new) | the same with a variable and an outer mover of the same name | keep: **reads the other variable (1 for 2), silently** |
| `t2` (new) | one unqualified lookup of `a` retains the namespace `legacy::a` and an alias `P::a = ::legacy::a` (legal: one entity) | keep: ill-formed, `a` is ambiguous (`acme::a` and `legacy::a` are two namespaces in the image). `acme::a::gm()`: ok |
| `qp` (new) | `legacy::q::a::gm()`; `a` reached through two directives in `q`, one relative, one spelled through the root | reroot: ill-formed, ambiguous. `acme::b::a::gm()`: ok |
| `al` (new, control) | `qp`'s unqualified twin | keep: **ok, same value**: the two paths appear in different scopes in the image |
| `ag` (new, N-1) | `Q::L::…`; the qualified lookup of `L` retains two aliases of one namespace, one denoting the staying view, one the moving | keep: ill-formed, `L` is ambiguous. `acme::a::gm()`, `legacy::a::ka()`: ok |
| `ck` (review r1, SF-1) | shared `f(1)`; unit 1 sees `legacy::a::f`, unit 2 `legacy::b::f` | `acme::a::f` fails unit 2, `acme::b::f` fails unit 1: a true contest. (Kept `f`, with the directives retargeted, compiles in both: the WP-245 hook would dissolve it.) |

## 2. The soundness boundary (Decide 1)

### 2.1 What P0 claims

P0 is a proposer; Kiln's parse of the image is the judge. P0's own obligation, the one WA-1 and WA-2 broke:

> **T1.** If P0 says `keep` or `reroot`, then in the image the name as written (or with the root's name respelled) is found **through the same declarations** Kiln recorded on its route, and those declarations denote what they denoted. If P0 says `spell_<s> V`, the found declaration is on side `s` in view `V`.

What stays the judge's (unchanged from 195-K §1.3): what else the new view holds that the pre-image lookup did not find (a resident of `--to`, an arrival).

T1 holds under four conditions. Each one names the finding that shows it is needed.

- **C1. A record is whole only if Kiln's spec says so and gives it a fail-closed state.** P0 reads a route from exactly one of these, and nothing else:

  | Record | Says it is whole by | Fail-closed state |
  |---|---|---|
  | a route set (`routes`, `qual_steps`, `route_selected`) | §18.16.1 presence, C1/C2/C5 | `RouteState::Incomplete`, `ROUTES_AMBIGUOUS` |
  | the first path (`Ast::udir_path_status`, `pattern_udir_path_status`) | §18.16.4 "`Complete` requires every directive to be verified" | `RefUdirPath::FailClosed` |

  `using_directive(id)` is **not** such a record: it is the innermost link (§18.7.3). It may be read only as evidence *that* a directive exists: to refuse, and to cross-check the two records above (G1, G2 in §2.3). It is never a path, and "no link" is never inferred from the kind of link it names (`un`). *(WA-1.)*
- **C2. P0 walks the image only through declarations that stand in it byte for byte as written.** A using-directive or alias on a route is trusted only when its own target name is alive as written (`W(T, S)` alive). A dead or unseen target is `unseen`. *(WA-2.)*
- **C3. One route is enough for an anchor; a step needs all of them when views can part.** An anchor's found declaration is one entity wherever it moves, so one verified route to it is sufficient, and other routes can only lose candidates. A step (a namespace or alias) is different: two routes to one namespace can come to denote its two views, and the image is then ambiguous (`t2`, `qp`, `ag`). §2.4 shows this can happen only when the lookup is made from a moving view (`cur = M`) and the result is a non-root namespace under the root; exactly there P0 needs an exhaustive route set, and answers `unseen` without one.
- **C4. A directive that crosses sides moves the scope its names appear in.** For unqualified lookup the nominated names appear in the nearest namespace enclosing both the directive and its nominee ([namespace.udir]/2). A directive at `M` that denotes the `S` view had that scope under the root; in the image it is outside the root, so anything in between hides the name (`sh`, `sv`). Such a step is dead for an unqualified component. Qualified lookup has no such scope and is not affected.

Two preconditions P0 relies on and does not check:

- **A-parent.** `--to` writes one component past the parent of `--from` (`FoldError::ToTail`, `spec/migrate.md` §4.6), so the scopes enclosing the root are the same in the image, and `need(Out)` stays alive for an unqualified name.
- **A-inline.** A moved opening of an inline namespace is inline in the image (the `M` view's first opening carries `inline`). `Inline` steps are transparent on that assumption. The coordinator should check render states it; if not, that is a render finding, not P0's.
- (A-as-written is C2's other half: the fold does not retarget a directive or alias whose target P0 read as alive. When WP-245 makes the fold's U1/U3 decisions readable, `denotes` reads them instead; nothing else changes.)

### 2.2 The walk W, amended

State `cur ∈ {Out, S, M}` as in 253r §2.2. Changes are marked **(new)**.

```
cur := Out if the leader follows `::`, else π(holder)
static check: any component with an Unseen event (§2.3)                    → Unseen
for each component c, leader through anchor:
    (new) if c is exposed (§2.4) and cur == M                              → Unseen
    R := c's routes to read:  a step: every route;
                              an anchor: the selected routes, or every route when none is selected
    for each route in R (each must hold; cur is restored between routes):
        for each step:
            Inline(n), Udir(d) with d the implicit directive of an unnamed namespace  → nothing
            Udir(d):  need(π(d))
                      t := Out if d's nominee is outside the root, else denotes(d)    (unseen → Unseen)
                      (new) if c's lookup is unqualified and π(d) == M and t == S      → Dead   (C4)
                      cur := t
        f := the route's found declaration
        f is the root namespace:             cur := root_side;  used_root := true
        (new) f is a namespace outside the root:   cur := Out
        f is any other namespace:            nothing
        f is a namespace alias:              need(π(f));  cur := Out if its target is outside the root, else denotes(f)
        otherwise (c is the anchor):         need(π(f))
    (new) a step's routes must all leave the same cur, else Dead; an anchor's are not compared
need(p):  alive iff p == Out or p == cur;  else Dead
```

- **Selected routes.** `route_selected(id, route)` (WP-4142 K-a). Read only at an anchor. A step always reads every route: "selected" prefers the exact raw declaration, and for two aliases of one namespace that hides the second one (`ag`).
- **"Each must hold" stays** for an anchor's selected routes (several paths to the one selected function). "Any one holds" would also be sound for an anchor; it is not taken, because it buys only minimality and costs a new argument. (Amended by WP-264: a selected argument-dependent route that dies at a bringer does not kill an anchor another route holds; `spec/migrate.md` §11.3 gives the argument.)
- **ADL routes** on a walked component are read as today: the found declaration alone. (Amended by WP-398: an ADL route with recorded bringers is read from each bringer's θ, not from the holder.)
- **(new) Placement and view must agree.** A found or step declaration whose π is `Out` while the namespace holding it is under the root, or whose π is `S`/`M` while it is not, makes its component `Unseen` (cause `placement`). π is lexical and the view is semantic; where they part, P0 cannot say which view holds the declaration.
- W stays a pure function of hand-buildable events. Two events are added: `Exposed` (unseen when reached with `cur == M`) and `Shift` (dead when reached). `Unseen` gains a cause.

### 2.3 Reading a component's routes (one reader, pin with WP-4142)

```
routes_of(c):
  route_state(c) == Incomplete, or route_flags(c) & ROUTES_AMBIGUOUS       → Unseen(route_incomplete)
  route_state(c) == Complete:
      each Route → (found, qual_steps(route), route_selected)              Ordinary and Qualified alike
      a complete empty set → nothing found
  route_state(c) == NotInScope:
      c's lookup is in a namespace or global, and c found something        → Unseen(route_missing)   Kiln defect (§18.16.1 presence)
      c's leader link is a specifier (decltype, splice) and c is not local → Unseen(specifier)
      c's lookup is unqualified:                                           the first-path record
          for each found declaration f (the row's, or each candidate of a dependent row's definition set):
              status := udir_path_status(c)   (pattern_udir_path_status(c, f) for a candidate)
              FailClosed                                                   → Unseen(path_fail_closed)
              Absent:      G1: using_directive(c) names a written directive → Unseen(record_disagree)
                           route (f, no steps)
              Complete(p): G2: using_directive(c) names a written directive not in p → Unseen(record_disagree)
                           route (f, Udir(d) for d in p)
```

- G1 and G2 compare two Kiln records that must agree; a disagreement is `unseen` and a Kiln defect to report, never a choice between them. A "written" directive is one that is not the implicit directive of an unnamed namespace.
- A step whose routes come from the first-path record, or from a `Qualified` set in which some route has a written `Udir` step, carries `Exposed` when its found declaration denotes a non-root namespace under the root (§2.4). A step read from an `Ordinary` route set does not: that set lists every distinct route (§18.16.4 C2).

### 2.4 Why exposure is exactly `cur == M`, and what K-g removes

- **L1 (no `M` from `S` or `Out`).** From `cur ∈ {S, Out}`, with every `denotes` computed as written, an alive route never reaches `cur = M`. A `need` that passes has π in `{S, Out}`; `denotes(d)` is the end of `W(T_d, S)` started at π(d) or `Out`, which by induction on nesting is in `{S, Out}`; the root's name gives `S`. So every alive route from such a state to a namespace under the root leaves `cur = S`, and any second route the record does not show, if alive in the image, denotes the same view. Agreement is automatic; **no exposure**.
- **L2 (from `M`, views can part).** From `cur = M` a relative chain gives `M` and a link spelled through the root gives `S`. Two routes to one namespace can then part: `t2` (a namespace and its alias), `qp` (two directive paths, qualified), `ag` (two aliases).
- **L3 (unqualified lookup, directives only: safe by scope).** With `Shift` (C4) in force, two *directive* paths to one namespace declaration cannot both hold at one scope in the image: the `M`-view path's names appear at a scope under `--to`, the `S`-view path's outside the root, and lookup stops at the inner one (`al`). The hazard for an unqualified step therefore needs a second **declaration**: an alias (`t2`).
- **L4 (qualified lookup, no written directive: whole).** A member of the named namespace or its inline set shuts directives out ([namespace.qual]/2), and the `Qualified` set has a route for "each declaration retained by lookup". Not exposed. (K-i in §6 asks Kiln to confirm a namespace and its alias are not coalesced there.)
- **The root itself and namespaces outside the root** have one view as written; never exposed.

So a step is **exposed** iff all of: its found declaration denotes a non-root namespace under the root (the namespace, or an alias whose resolved target is one); and its routes are not an exhaustive set, meaning (a) an unqualified lookup with no route set, or (b) a `Qualified` set with a written `Udir` step on some route. It makes the walk `Unseen` only when reached with `cur == M`.

- (a) is the common shape: `sys::fs::x` or `detail::f` written inside a moving `namespace llvm {`, and every relative alias or directive target in a moving opening (`namespace L = a;`). **K-g ends it**: with a route set on those rows the reader's `Complete` branch takes them, every route is walked, and `t2` becomes a disagreement (`Dead`, then the direct spelling) instead of `unseen`. No Slip code changes; only expectations.
- (b) is rare (a namespace name found *through a using-directive in a qualified lookup from a moving view*). It stays `unseen`, counted; K-h is asked only if the count on LLVM is not 0.

### 2.5 The boundary table

One answer per shape and pin. "walk" means the route is read from the record named and walked by §2.2; every `Incomplete`, `FailClosed`, ambiguous, guard or placement case is `unseen` on every pin and is not repeated.

| # | Component: its lookup, what it found | Today `ad39b2f43` | WP-260 pin (WP-4004) | Pin with WP-4142 | With K-g |
|---|---|---|---|---|---|
| U1 | unqualified; a function (a row with a route set) | walk: `Ordinary` routes, whole chains (`route_udirs`) | same | walk (`qual_steps`, inline steps too) | same |
| U2 | unqualified; a type, variable, enumerator, template, or a using-shadow of one | no `using_directive`: walk. **Any link, the implicit unnamed one included: `unseen`** | walk: first path | same | same |
| U3 | unqualified; the root, a namespace outside the root, or an alias of one | as U2 | walk: first path | same | walk: route set |
| U4 | unqualified; a non-root namespace under the root, or an alias of one | `cur` `S`/`Out`: as U2. **`cur` `M`: `unseen`** | `cur` `S`/`Out`: walk. **`cur` `M`: `unseen`** | same as WP-260 | **walk: every route** |
| U5 | unqualified; dependent row with a definition set | `unseen` (no per-candidate path) | walk: `pattern_udir_path_status` per candidate | same | same |
| Q1 | in a namespace, or after `::`; the anchor | no `using_directive`: walk. Any link, or a dependent set: `unseen` | walk: first path of the selected declaration; dependent per candidate | walk: `Qualified` routes, selected | same |
| Q2 | in a namespace, or after `::`; a step that is the root, outside the root, or an alias of one | as Q1 | walk | walk: every route | same |
| Q3 | in a namespace; a step that is a non-root namespace under the root, or an alias of one | no link, `cur` `S`/`Out`: walk. **Else `unseen`** | `cur` `S`/`Out`: walk. **`cur` `M`: `unseen`** (one declaration recorded) | no written `Udir` step: walk every route. **Written `Udir` step and `cur` `M`: `unseen`** | same (K-h would walk it) |
| C | in a class or enumeration | not walked (a tail) | same | same | same |
| Sp | after `decltype(…)::` or a splice, anchor not local | `unseen` | `unseen` | `unseen` | `unseen` |

Steps, on every pin where the route is walked:

| Step | Rule |
|---|---|
| written `Udir(d)` | `need(π(d))`; then `Out` or `denotes(d)`; unqualified component with π(d) `M` and `denotes(d)` `S`: dead (C4) |
| namespace alias found | `need(π)`; then `Out` or `denotes` (§3) |
| `Inline(n)`; the implicit directive of an unnamed namespace | transparent |
| using-shadow found | `need(π(shadow))`; its declarator is its own written name |

The table is why §5 folds WP-259 in: the first two columns are sound only by refusing most of what LLVM writes (U2 today; Q3 on both, which kills `reroot` for every `llvm::sys::x`).

### 2.6 P0 from the walk

253r §2.3's table stands with row 1 made exact:

| # | Premise | Outcome |
|---|---|---|
| 1 | a static `Unseen`; or `W(name, S)` is `Unseen`; or `W(name, S)` is dead, the name passes the root's own name, and `W(name, M)` is `Unseen` | `unseen` |
| 2–5 | as 253r §2.3 rows 2–5 (and the `none` row the spec put second) | `keep`, `reroot`, `spell_<s> V`, `split` / `view_split` / `none` |

`unseen` is not replaced by the direct spelling even where that spelling would be right: it would write edits (`sys::fs::x` → `acme::sys::fs::x` inside `namespace acme`) that K-g then turns back into `keep`.

**Counters.** `m4.rq.p0.<class>.unseen` stays; add `m4.rq.unseen.<cause>` over class D and N names, causes `route_incomplete`, `route_missing`, `path_fail_closed`, `record_disagree`, `specifier`, `placement`, `alias_dead` (§3), `step_multi` (exposure (a)), `step_paths` (exposure (b)). `m4.rq.hold_gap_udir` returns to 253r §4's meaning: an unqualified name whose walk died at a written directive's `need` or `Shift`; its outcome is the direct spelling, not `unseen`.

**The census stop.** The 0.5 % bar is read over class D and N names, per cause. `step_multi` is expected to exceed it on LLVM until K-g is on the pin; that number is K-g's urgency and is reported, not tuned. Any *other* cause over the bar, or `contested_unseen` not 0 from another cause, stops the unit as before.

**Pins for a refusal (amends 253r §2.5, for WP-249).** For `unseen`: the movers among the units of every declaration on the recorded part of the route (found, steps, aliases, and the hops of every `denotes` target walked), and the holder's unit when the name is not rooted. With all of them staying, `cur` is never `M`, so `step_multi`, `step_paths` and `alias_dead` cure next round. The other causes are Kiln limits or defects; they may refuse again and never produce a wrong image.

## 3. Aliases and `denotes` (Decide 3)

`denotes(d)`, for a namespace alias or a written using-directive `d` whose target is under the root:

```
T := d's target name (the rows d holds; role ns-alias or using-directive)
no rows, a cycle, or a target that is not a namespace                      → unseen (alias_dead)
w := W(T, S), started at Out if T follows `::`, else at π(d)
w is Alive{cur}                                                            → cur
w is Dead or Unseen                                                        → unseen (alias_dead)
```

- **There is no "passes through the root" arm.** A target through the root's name gives `S` because the `Root` event sets `cur := S` in `W(·, S)` and the rest of the walk stays alive, not because the name mentions the root.
- **A dead target is `unseen` in every position**: `M2 = legacy::L` with `L` a moving alias (`a1`); `L2 = ::legacy::L` inside the root (`a1b`); a relative target whose hop is on the other side. P0 proposes `reroot` or a spelling for that target as its own written name; it does not also assume that edit when reading names through the alias.
- **An alias of an alias** is `unseen` exactly when some link's own target is dead or unseen as written; otherwise the walk passes through each (`need(π)` at each alias, `denotes` of each). Across sides: an alias at `Out` or `S` naming an alias at `M` is dead (`need(M)` fails), so `unseen`. An alias at `M` naming, by a relative name, an alias at `M` is alive and denotes what the inner one does. An alias at `M` naming `::legacy::X` with `X` staying denotes `S`.
- **`denotes` is always computed with `root_side = S`**, also inside `W(name, M)`: the alias's bytes do not change because the name using it is rerooted.
- **Exposure applies inside target walks.** `namespace L = a;` in a moving opening is an unqualified step from `cur = M`: `unseen` (`step_multi`) until K-g, then `M`.
- **What `keep` through an alias assumes** is A-as-written. `NA::ka()` with `namespace NA = legacy::a;` keeps because `need(S)` passed, which also proves the `S` view exists; if the fold later retargets `NA`, `denotes` must read that decision in the same round (WP-245).
- The WA-2 shapes after this rule: `M2::ga` and `M2::gm` are `unseen`; `legacy::L2::ga` is `unseen`; the targets `legacy::L` and `::legacy::L` are `reroot` once K-g lets `L`'s own target be read (`unseen` before).

## 4. Contest kinds (Decide 4)

A site is contested when two or more observers propose there and two keys differ, or one observer proposes two keys (unchanged). Keys are RQ-18's.

A contested site is in the first kind whose predicate holds:

| # | Kind | Predicate on the site (over every observer) |
|---|---|---|
| 1 | `contested_refused` | some found declaration lies in a refused opening |
| 2 | `contested_h` | some found declaration breaks H |
| 3 | `contested_unseen` | some key is `unseen` |
| 4 | `contested_side` | one keyed entity is found on two sides |
| 5 | `contested_split` | the union of the walks' demanded sides (`Out` counts) has two or more sides |
| 6 | `contested_view` **(new)** | that union has at most one side |

- **Totality.** Predicates 5 and 6 are complements, so one of them holds at every site. First match makes the kind unique. Hence, on every round, refused or not:
  `contested = contested_refused + contested_h + contested_unseen + contested_side + contested_split + contested_view`.
  This is an identity of the tally, not a property of LLVM. `rq_tally_kinds_are_total` enumerates every combination of the three marks, the eight demanded-side sets and "one entity on two sides or not" and asserts exactly one kind.
- **On a refusal-free honest round** (`refused_tus = 0`, `unplanned_waived = 0`, no H break) kinds 1 and 2 are 0 by definition, so every contest is `unseen`, `side`, `split` or `view`.
- **What `contested_view` means (lemma V).** All walks at the site demanded one side `s`, or none, and no key is `unseen`. Then:
  - two `spell` keys have the same side (a spell's side is a demanded side) and so differ in the namespace path: **same side, different view**. This is SF-1 (`spell_m legacy::a` against `spell_m legacy::b`).
  - `split` is impossible (it demands two sides), and so is `keep` against `reroot` (the keeper demands `S` or `Out` after the root's name, the rerooter `M`: kind 5, as `p13`).
  - what remains is `keep`, `spell_s V`, `view_split` or `none` against each other with one demanded side: the observers reach the name by different routes on one side (one through an alias that re-enters the other view, one directly).
  So: *the observers agree on the side and disagree on the namespace or the route*. It is a true contest (`ck`).
- **Downstream (WP-249, K5).** `contested_view` is handled as `contested_split` is: no one spelling serves every observer, so no claim. SF-1's own instance would dissolve if the fold paired the shared header's directives (`ck` with `SPELL=f`); that is the WP-245 hook, not P0.
- The errata's sentence "No contest is of no kind" becomes true by the identity. The old invariant (`… − contested_split = 0`) is deleted; nothing replaces it but the identity and the measured expectation that `contested_side` and `contested_view` are small on LLVM.

## 5. Order: fold WP-259 in (Decide 2)

**Fix round 2 waits for the pin that holds WP-4004 and WP-4142, and is built once on Kiln's complete routes. WP-259 and 253r's "253b" cease to exist as separate packages.**

- **Today's pin cannot carry a sound walk that measures anything.** By C1 every non-call name with any `using_directive` link is `unseen` there (U2), and in an LLVM `.cpp` file that is nearly every type reached through `using namespace llvm;`. The round would stop at its own census.
- **A WP-4004-only pin is sound for unqualified anchors and no better for the rest** (Q3: every rooted step from a moving view `unseen`, so no `reroot` below one level). It would need its own reader for qualified components, discarded hours later. Both wrong answers of FR1 were in exactly such bridging code (253r §7 item 2 and the `Root → S` arm).
- **Waiting costs wall time only.** K1 writes no claim. WP-4142 has passed review and lands this morning; the pin move is mechanical (WP-233 template). If WP-260 has not merged when Kiln PR #1128 does, retarget WP-260 at the new Kiln main; otherwise one more pin move.
- **What may start now, on the branch, with no pin dependence:** §3 (`denotes`), §4 (kinds, the exhaustive test), the two new events and the hand-built walk tests, the proof fixtures as sources. The route reader (§2.3) and every parsed expectation wait for the pin.
- **Fallback.** If #1128 is not on Kiln main by 12:00 ET today, tell the operator and build FR2 on the WP-260 pin from the table's second column. It is sound; WP-259 then reopens as the flip. Do not build on today's pin in any case.
- **K-g** goes to kiln-helper now. If it is on Kiln main before FR2's parsed tests are written, move the pin once more and write the "with K-g" expectations directly. Otherwise FR2 lands the interim expectations and **253c** (S, tests only, after the pin move) flips them.

## 6. Kiln requests (Decide 5)

To kiln-helper at once, with the three sources named (it cannot read Slip's repository: paste them).

- **K-g (needed; critical path for the migration). Route sets for unqualified names that denote a namespace.**
  - *Scope.* Add to §18.16.1: an unqualified name whose lookup result is a namespace or a namespace alias. That is the leader of a nested-name-specifier (`a::f`), and the unqualified leader of a using-directive's or alias-definition's target (`using namespace det;`, `namespace L = a;`).
  - *Shape.* `Ordinary` routes with today's semantics (§18.16.4 C2, "lists every distinct route"): one route per retained raw declaration and distinct path; `scope`, `udir`, `path` as for a function. `found` is the raw declaration: the alias when lookup found an alias, the namespace's declaration when it found the namespace.
  - *Semantics that matter.* A namespace and an alias of it, or two aliases of one namespace, retained by one lookup are **distinct declarations and are not coalesced**: each has its routes. `ROUTES_COMPLETE` means every retained declaration and every path. `route_selected` is true for the routes of the declaration the row records in `found`. Fail closed as today.
  - *Why.* Under a relocation a namespace under the root has two views. Two routes of one lookup can come to name different views, and the image is then ambiguous (`t2`). One path (WP-4004) cannot show that; Slip must refuse every such name from moving code, which on LLVM is every `sys::…`, `detail::…` written inside `namespace llvm {`.
  - *Tests.* (1) `t2_pre.cpp`: `a` in `a::gm()` has two routes, to the namespace `legacy::a` with no step and to the alias `legacy::P::a` through `using namespace P;`. (2) `al_pre.cpp`: `a` has two routes to one namespace, through `using namespace b;` and `using namespace ::legacy::b;`. (3) `namespace legacy { namespace a { int g(); } int h() { return a::g(); } }`: one route, no steps. (4) the target rows of `namespace L = a;` and `using namespace det;` have sets. (5) the cost on `<bits/stdc++.h>`.
  - *Minimum acceptable instead:* a per-row bit "this lookup retained more than one declaration" for those rows. Slip would refuse where it is set. The route set is preferred: Slip's reader takes it with no code change.
- **K-i (confirm, with a conformance test).** A `Qualified` set records one route per raw declaration when the lookup retains a namespace and an alias of it (the alias in an inline namespace of the qualifier), or two aliases of one namespace. C2's coalescing ("declarations of the same entity from several nominated namespaces") must not merge distinct alias declarations, or an alias with its namespace. Test: `ag_pre.cpp`, `L` in `Q::L::gm()` has two routes, one per alias.
- **K-h (wanted, not urgent; send with the count).** A `Qualified` set whose retained declaration is a namespace or an alias lists every distinct path, not one (C2 today: "makes no claim about discarded paths"). Test: `qp_pre.cpp`, `a` in `legacy::q::a::gm()` has two routes. Slip counts the names that need it (`m4.rq.unseen.step_paths`); if that is 0 on LLVM it can wait.
- **K-j (confirm).** Whether `Ast::udir_path(id)` lists the implicit directive of an unnamed namespace (`un_pre.cpp`: is `v`'s path `[legacy→x]` or `[legacy→x, implicit]`), and that `using_directive(id)` may name that implicit directive. Slip is right either way (it is transparent and the guards skip it); the answer goes in §18.16.4.
- **Not asked.** All paths for anchors; route sets for unqualified types and variables (the first path is enough, C3); class-qualified components; the WP-4142 leftovers (a failed qualified friend redeclaration, dependent `::new`, ambiguous and failed lookups): each is fail-closed and is `unseen` or `none` here.

No fix-up in Slip while these are open: exposure is a refusal, not a guess.

## 7. Changes to WP-253 fix round 2

Bug classes, for the brief: **(i) a record that holds part of a route read as the whole route** (WA-1, `un`, `t2`, `qp`); **(ii) a fact derived from a walk that is not alive as written** (WA-2); **(iii) a route that is alive but whose lookup scope moved** (`sh`, `sv`); **(iv) a contest outside every kind** (SF-1). The implementer runs variant probes per class and lists them.

Pin: Kiln main with WP-4142 (§5). Branch `wp/253-p0-per-name`.

1. **`rows.rs`, the reader.** Replace `component()`'s events-from-found-declarations and `directive_link` with §2.3: route sets through `qual_steps` and `route_selected`; the first-path record for unqualified rows without a set; guards G1, G2; causes on `Unseen`. Delete `directive_link` and its "assumes nothing about the path's length" comment. `is_unnamed_namespace_directive` stays, used only for transparency and in the guards.
2. **`rows.rs`, the walk.** §2.2: `Udir` steps (`need`, then `Out` or `denotes`); events `Exposed` and `Shift`; `cur := Out` at a namespace outside the root; route agreement compared for steps only; selected routes at anchors only; the placement check. `p0` row 1 as §2.6.
3. **`rows.rs`, `denotes`.** §3: one function for aliases and directives; delete the `Root → S` arm in `denotes_walk`; `Dead` and `Unseen` both give `None` with cause `alias_dead`. Index directive targets as `alias_targets` does aliases (rows with role `using-directive` held by the directive).
4. **`mod.rs`, contests.** Kind 6 `contested_view`, counter `m4.rq.contested_view`; the identity; delete the old invariant's text. `SiteProposal` is unchanged.
5. **Counters.** `m4.rq.unseen.<cause>` (§2.6); `m4.rq.hold_gap_udir` redefined (§2.6).
6. **`spec/migrate.md` §11.1–§11.3.** §11.1: `denotes` as §3; step and exposure terms. §11.3: the walk of §2.2, the reader of §2.3 in place of "Events on today's Kiln pin", the outcome row 1, C1–C4 as RQ-19 to RQ-22, the kinds table and identity of §4, the census reading of §2.6. RQ-16 gains the causes.
7. **`docs/wp/WP-253.md`.** Fix round 2 with this note as the contract; WP-259 marked folded in.
8. **Ledger.** `route_unseen` gets one line per cause that depends on Kiln: `step_multi` → K-g, `step_paths` → K-h.
9. **Carried to WP-249:** the pins of §2.6; `contested_view` treated as `contested_split`.
10. **Not in this round:** "any selected route" for anchors; `denotes` following the fold (WP-245); the start side of a qualified definition at file scope (253r "Not changed").

## 8. Tests (Decide 6)

All permanent, none `zz`. Parsed unless marked (h) for hand-built. "now" is the pin with WP-4142; "K-g" is the expectation 253c flips to. Sources named `x_pre.cpp` are in `cxx/`, clang-checked; the stay sets are the ones their comments give.

**The re-check's probes, each a named test:**

| Test | Probe / proof | Expected |
|---|---|---|
| `rq_unqualified_udir_outer_link_other_side_not_keep` | `zz-g3` (`g3_pre`), `zz-g4` (`g4_pre`) | `v`, `T`: `spell_out x`; `m4.rq.hold_gap_udir` counts them |
| `rq_unqualified_udir_outer_link_calls_not_keep` | `zz-g1`, `zz-g2` (review r1 `g1_*`, `g2_*`) | `f`: `spell_out x` when the basis admits it; else the extract refusal, asserted as such |
| `rq_alias_of_moving_alias_not_keep` | `zz-a1` (`a1_pre`) | `M2::ga`, `M2::gm`: `unseen` (`alias_dead`). Target `legacy::L`: now `unseen`; K-g `reroot` |
| `rq_rooted_alias_through_moving_alias_not_reroot` | `zz-a1b` (`a1b_*`) | `legacy::L2::ga`: `unseen` (`alias_dead`) |
| `rq_contest_same_side_different_view_has_a_kind` | `zz_r1_ck` (`ck/`) | `contested` 1, `contested_view` 1, the identity |

**Route agreement (N-1):**

| Test | Proof | Expected |
|---|---|---|
| `rq_walk_route_agreement_two_aliases` | `ag_pre` | `Q::L::gm`, `Q::L::ka`: never `keep`. Now `unseen` (`step_multi` at `Q`). K-g: `spell_m legacy::a` and `spell_s legacy::a`, by disagreement |
| `rq_walk_every_selected_route_is_read` | two `namespace legacy { using namespace x; }`, one opening staying, one moving; a staying holder calls `f(1)`, `x::f` outside the root | two `Ordinary` routes; `spell_out x` |
| `rq_walk_two_routes_must_agree` (h, kept) | — | `Dead` for a step; **not compared at an anchor** (new case) |

By L1 no parsed input can make two alive routes of a step disagree before K-g (it needs `cur = M` and a second route, and that is `Exposed`). So mutant X1 is killed by a parsed fixture only at 253c; until then by the hand-built test. The second test above is the parsed pin for "every route is read", which is reachable now.

**New classes:**

| Test | Proof | Expected |
|---|---|---|
| `rq_unqualified_udir_unnamed_inner_link_not_keep` | `un_pre` | `v`: `spell_out x` |
| `rq_udir_scope_shift_call_not_keep`, `_variable_not_keep` | `sh_pre`, `sv_pre` | `f`: `spell_s legacy::det`; `v`: `spell_s legacy::q::det`. (h) on a hand-built world as well, in case no basis lets the holder move |
| `rq_udir_cross_side_qualified_is_walked` | `legacy::q::f(1L)` over `sh_pre`'s declarations | `reroot` (C4 is for unqualified lookup only) |
| `rq_step_two_declarations_not_keep` | `t2_pre` | `a::gm`: now `unseen` (`step_multi`); K-g `spell_m legacy::a` |
| `rq_step_qualified_two_paths_not_reroot` | `qp_pre` | `legacy::q::a::gm`: `unseen` (`step_paths`), now and with K-g |
| `rq_step_exposed_from_moving_holder` | `namespace legacy { namespace a { int gm(); } int h() { return a::gm(); } }`, all moving | now `unseen` (`step_multi`); K-g `keep` |
| `rq_step_from_staying_holder_keeps` | the same with `a::ka`, `h` and `ka` staying | `keep` (L1) |
| `rq_step_from_file_scope_directive` | `using namespace legacy;` at file scope; `a::ka()` (stays), `a::gm()` (moves) | `keep`; `spell_m legacy::a` |
| `rq_denotes_dead_or_unseen_target_is_unseen` (h) | — | every row of §3's rule |
| `rq_route_record_disagreement_is_unseen`, `rq_route_path_fail_closed_is_unseen`, `rq_route_ambiguous_set_is_unseen`, `rq_route_missing_on_qualified_component_is_unseen`, `rq_placement_view_mismatch_is_unseen` (h) | — | `unseen`, each with its cause |
| `rq_walk_exposed_only_from_m`, `rq_walk_shift_is_dead`, `rq_walk_namespace_outside_root_sets_out` (h) | — | the events of §2.2 |
| `rq_tally_kinds_are_total` (h) | — | exactly one kind for every combination; the identity |

**Carried from 253r §6 "253b"** (now this round, names unchanged): `rq_route_udir_first_hop_moves_reroot`, `rq_route_udir_prefix_component_reroot` (F1 shapes: `reroot`), `rq_route_selected_only`, `rq_route_udir_path_of_two_reroot`, `rq_route_udir_readonly_nominates_owned_direct`, `rq_route_udir_first_hop_stays_keep`, `rq_route_prefix_through_staying_directive_direct`, `rq_route_inline_step_transparent`, `rq_route_unnamed_namespace_step_transparent`, `rq_route_global_qualifier_through_directive`, `rq_route_unqualified_udir_stays_holder_moves`, `_moves_holder_stays`, `rq_route_incomplete_is_unseen`, `rq_route_cycle_is_first_path`.

**FR1 tests whose expectation changes:**

| Test | Was | Now | K-g |
|---|---|---|---|
| `rq_name_anchor_found_through_qualified_using_directive` | `unseen` ×2 | `reroot` ×2 | same |
| `rq_side_text_global_qualifier` (`::f` through a file-scope directive) | `unseen` | walked: `spell_m legacy` for a mover | same |
| `rq_unqualified_udir_other_side_is_unseen` (h) | `unseen` | renamed `…_is_dead_and_counted`: direct spelling, hold gap 1 | same |
| `rq_unqualified_udir_hold_gap_counted` | `unseen`, gap 1 | `spell_out x`, gap 1 | same |
| `rq_alias_in_moving_opening_reroots` (`p11`) | `reroot` | `unseen` (`step_multi`: `L = a` from a moving opening) | `reroot` |
| `rq_name_anchor_alias`, middle and terminal positions; `rq_walk_route_declaration_variants`, the cases with a relative alias or directive target in a moving opening | `reroot` / `spell_s` | `unseen` (`step_multi`) | as FR1 |

The last two rows are the visible price of C3 before K-g. Each such test states both expectations, so 253c is a one-line flip per case.

**Mutants that must die:**

| Mutant | Killed by |
|---|---|
| M1 the reader takes only the last directive of a path | `rq_unqualified_udir_outer_link_other_side_not_keep` |
| M2 an implicit unnamed link read as "no path" (the first-path status not consulted) | `rq_unqualified_udir_unnamed_inner_link_not_keep` |
| M3 `denotes` returns `S` for a dead target through the root | `rq_alias_of_moving_alias_not_keep`, `rq_rooted_alias_through_moving_alias_not_reroot` |
| M4 `denotes` returns the dead walk's last `cur` | `rq_denotes_dead_or_unseen_target_is_unseen` |
| M5 `Shift` not emitted | `rq_udir_scope_shift_*` |
| M6 `Shift` emitted for qualified lookup too | `rq_udir_cross_side_qualified_is_walked` |
| M7 `Exposed` ignored | `rq_step_two_declarations_not_keep`, `rq_step_exposed_from_moving_holder` |
| M8 `Exposed` also from `S` | `rq_step_from_staying_holder_keeps` |
| M9 a `Qualified` step with a written `Udir` not exposed | `rq_step_qualified_two_paths_not_reroot` |
| M10 a step reads only its selected route | `rq_walk_two_routes_must_agree`; `rq_walk_route_agreement_two_aliases` at 253c |
| M11 only the first route of an anchor read | `rq_walk_every_selected_route_is_read` |
| M12 guard G1 removed | `rq_route_record_disagreement_is_unseen` |
| M13 `contested_view` dropped, or its predicate not the complement | `rq_tally_kinds_are_total`, `rq_contest_same_side_different_view_has_a_kind` |
| M14 a directive step's `need` dropped | `rq_route_udir_first_hop_stays_keep`, `rq_route_udir_first_hop_moves_reroot` |
| X1 route agreement removed | hand-built now; the `ag` fixture at 253c |
| FR1's W5–W11, U2, K1–K3, O1–O3, F2, F5 | their FR1 tests (U1, U3, U4 and D1 die with the code they mutated) |

## 9. For the operator

1. Both wrong answers had one cause: Slip trusted a record that showed part of the path (the last using-directive, or an alias target it had itself decided to change). The rule now is that Slip follows only what Kiln states is the whole path, and only through declarations that are left untouched.
2. Checking that rule turned up three more cases of the same family, each confirmed with clang; two of them bind a different function or variable without an error. They are closed in the design before any code is written.
3. Fix round 2 should not be built on today's Kiln pin. Kiln's complete records (two packages, one merged, one landing this morning) remove the hand-written bridge that failed twice. The cost is a few hours of waiting.
4. One Kiln record is still missing (K-g). Without it Slip must refuse, not guess, names like `sys::fs::x` written inside the moving namespace; that will show as a high "unseen" count on LLVM until Kiln adds it. It is a small request and should go out now.
5. The contest counters now add up by construction.

## 10. Not verified

- **Kiln's answers.** Nothing here was run against Kiln. That a `Qualified` set keeps both declarations when a namespace and its alias are retained (L4, K-i); that `udir_path_status` covers every unqualified non-function row; that `route_selected` is true for a namespace component's one route: all from spec text.
- **L3** (two directive paths cannot meet at one scope in the image) is an argument plus one proof (`al`); I did not enumerate block-scope directives against it. A block-scope directive has its function's π, so the argument reads the same.
- **`step_multi`'s size on LLVM** is a guess (over the bar). The census measures it.
- **Fixtures `sh`, `sv`, `g1`, `g2`** may be held or refused by the fold before P0 sees them; then they are pinned on a hand-built world and the test says so.
- **A-inline** (render keeps a moved inline namespace inline) is assumed, not read.
- **"Any selected route" for anchors** is argued sound and left out.
