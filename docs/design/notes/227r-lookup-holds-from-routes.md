<!-- Design 227r (Fable, 2026-12-01), taken as the design. Proofs and LLVM census: branch `review-probes/design-227r`. -->

# Design 227r: lookup holds read from Kiln's routes (revisit of F1-ADL package 1)

Fable design revisit, 2026-12-01, under revisit trigger (c). It amends `docs/design/notes/f1-adl-lookup-holds.md` (F1): §6 (the interim) is withdrawn, §3.1 is narrowed, §3.2's extract is specified here, §7's packages are replaced by §5 below. F1 §1–§4 and Amendment A3 stand.

Evidence, all in `review-probes/design-227r: `:
- `cxx/*.cpp` with `cxx/RESULTS.txt`: clang++-19 exit status of every pre, wrong and design image named below.
- `cxx/*.kiln-main.txt`: `-fkiln-dump-written-refs` of each pre-image by Kiln `origin/main` `0b7742338` (built here, debug).
- `census/`: route rows of LLVM translation units dumped by that Kiln (`census2.txt`: 6 TUs of lib/IR and lib/Support by shape; `census-support.txt`: lib/Support).

"Main" below is Kiln `0b7742338`; "the pin" is `49015a109`.

## 0. Verdict and the decision of Q1

**Decision: (A). Close PR #81 unmerged. Package 1 is dropped; the extract of `lookup_holds` from Kiln's routes replaces it, at a Kiln pin that holds WP-3885.**

1. Every wrong answer of the review is in code that answers a lookup question Kiln already answers on main. I dumped all seven repros with main: each row carries the route that the head's code failed to derive (§3). No fix of package 1 can close them without more lookup code in Slip (following directives, mapping implicit constructs to holders, choosing per instantiation), which the operator's rule forbids.
2. The fold side is done: fact kind 7 and `S4Adl` are on Slip's main (WP-226). What is missing is one extract that translates rows to `HoldRow`s. That is one package, not two, and it deletes more code than it adds.
3. Main parses LLVM with routes on: all 139 TUs of lib/Support and 3 of lib/IR exit 0, with no `how=adl|both` row without routes. **Ten rows in lib/Support are `routes=incomplete`** (`Unix/Process.inc:63`, `Unix/Signals.inc:529`, `Unix/Program.inc:233`: a `.inc` repeats the `.cpp`'s `using namespace llvm;`, and Kiln fails closed on two directive paths; `cxx/v15_dup_directive.cpp`). Under 2.6 rule 1 each fails its TU's extract, so this is a Kiln request that blocks a clean lib/Support run (§7 item 4a); Slip does not read around it.
4. Three things this revisit found that the brief did not ask about, each with a proof:
   - **K-D1, a Kiln defect on main (blocking the LLVM run):** a per-specialisation row of a call can lack `how`, the ADL set and the routes (`cxx/kd1_body_row_no_routes.cpp`; LLVM `ADL.h:29`). Such a row is indistinguishable from a non-call reference, so Slip cannot fail closed on it. It goes to kiln-helper now (§7 item 2).
   - **F1 §3.1's H-dep is too wide.** Giving every per-specialisation row a hold makes every dependent named call an iff tie between a template and its callee (712 such rows in 6 TUs). §2.3 narrows it to what requalification cannot own.
   - **Arrivals (I2) are still open** exactly as F1 §4 left them (`cxx/v14_*`: a stop scope emptied on the holder's side; the wrong image fails to compile). Not closed here; it is package P4 and Kiln WP-3886 part E. So "no known wrong answer on LLVM" after P1–P3 means: no known wrong *retention*; an arrival is caught by verify, not planned.
5. PR #81's tests are kept: its `adl_hold_*` render tests and the narrowed `render_wp221_f1_adl_using_silent` carry into P1 as fixtures (expectations per §5). Its `keyless.rs` changes are not carried.

## 1. Q1 weighed

| | (A) extract from routes | (B) fix package 1 |
|---|---|---|
| Correctness | Slip reads `found`, bringers, directive, per-instantiation and token-less rows. No lookup code. | WA-3 needs directive following, WA-1 needs a construct-to-holder map, SR needs per-instantiation choice: three new emulations, each a class the next review reopens (trigger (b)). |
| Time to an LLVM run | WP-233 (pin, already running) + P1 (extract) + P3 (measure). P1 can start on WP-233's branch today. | A fix round, a re-review, then the same P1 anyway (package 4 was always planned); the interim is thrown away. |
| Quota | One implementation unit and its review. | Two. |
| Risk | K-D1 (§7 item 2). The pin move is decided already (§4). | Stays at the pin, but ships iff ties and the 41-pin over-tie. |

## 2. The rules: a hold from Kiln rows alone (Q2)

Slip iterates four Kiln tables and reads, per row, only what is listed. It runs no lookup, follows no scope chain, and names no function (`begin`, `get`) or role.

### 2.1 Inputs

| Row | Selected entity | Routes | Holder |
|---|---|---|---|
| `WrittenRef` (entry) | `entity` | `routes(id)`, `routes_complete(id)` | `holders(id)` if `REF_GROUP`, else `enclosing` (§18.3) |
| `SpecRef` (one per specialisation, §18.13.6) | `entity` (`SPEC_BUILTIN`: none) | `spec_routes(row)`, `spec_routes_complete(row)` | the holder(s) of `row.entry`, the pattern's entry |
| `SubstRef` (§18.14) | `entity` | `subst_routes`, `subst_routes_complete` | the holder(s) of `row.entry` |
| `TokenLessSelection` (§18.15) | `entity` | `token_less_routes`, `token_less_routes_complete` | `holder` (Kiln WP-3957). Absent at main: see 2.6 |

- **Per-instantiation selection** is the `SpecRef` row itself. A pattern's entry (`(dependent)`) and its definition found set (`found_rows()`, `def=`) produce **no** hold: nothing was selected. `found_rows()` is no longer read for holds.
- A row has routes iff a non-member function was selected (Kiln C1). No routes, complete: no hold (member, built-in).
- `Route.found` is the declaration lookup returned. If it is a using-shadow, its unit is the unit of its using-declaration (`Ast::shadow_using`); the target is never consulted.
- Bringers are `AdlSet::bringers(ns)` of the row's set (`adl_set`, `spec_adl_set`, `token_less_adl_set`).

### 2.2 `uref(d)`: a declaration's `UnitRef`

This is Slip's unit model, not lookup. It uses the functions that exist: `ns_cache.under_from`, `unit_holding`, `holder_of`, `unit_key_why`.

| `d` | `UnitRef` |
|---|---|
| not under `from`, or `Holder::Outside` | `fixed` |
| `Holder::Unit(w)`, `unit_key_why(w)` is `Ok(key)` | `keyed(key)` |
| … is `Err(Some(cause))` (keyless) | `pinned`, labelled as WJ2 labels it |
| … is `Err(None)` (content-keyed: `static_assert`, using-enum) | see 2.5 |
| `Holder::Text` | a bringer, a found declaration or a directive: `lookup_unknown`. A holder: see 2.5 |

Call a `UnitRef` *constant* when it is `fixed` or `pinned` (σ = S under every plan).

### 2.3 Which rows get a hold (replaces F1 §3.1)

A row with a complete, non-empty route list gets a hold **unless** it is a *requalifier's row*: all of
- it is an entry (not a `SpecRef`, `SubstRef` or token-less row) **or** a `SpecRef`/`SubstRef` of a named call;
- its role is a named reference (not `Operator`, not `UdSuffix`);
- its token is in editable text outside a macro body (the existing tier test; not read-only);
- `how` is `Unqualified` or `Both`;
- **every** route's `found` is a declaration of `entity` itself (no using-shadow), and `uref(entity)` is `keyed`.

Those rows stay with `09` R2–R5, R6a and R9, as on main today. Everything else is a hold, with the class the first matching line gives:

| Class | Row |
|---|---|
| `h_op` | role `Operator` or `UdSuffix` |
| `h_imp` | token-less row |
| `h_ro` | token in read-only text or a macro body |
| `h_ent` | a route's `found` is a using-shadow; or `uref(entity)` is not `keyed` (keyless, hidden friend, **outside the root**) |
| `h_dep` | a `SpecRef` or `SubstRef` with `how == Adl` |
| `h_named` | an entry with `how == Adl` |

Two changes from F1 §3.1, both deliberate:
- **`h_ent` now covers "found through a using-declaration" and "entity outside the root".** A requalifier respells by entity; when lookup found a shadow, or the entity's name does not change, no respelling keeps the route (WA-2).
- **`h_dep` no longer covers every per-specialisation row.** A dependent named call found by ordinary lookup at its own declaration is R9's, exactly like the non-dependent one. Otherwise each such row is an `ord_ns` iff between a template and its callee, and stays cascade through the call graph (census: 712 rows of that shape in 6 TUs, against 12 dependent operator rows found under the root).

### 2.4 Route translation

For each Kiln route, with `f = uref(found)` and `h` the holder (2.5):

| Kiln route | Written as | Dropped as always alive when |
|---|---|---|
| `AdlFriend { class }` | never | always: the class is associated wherever it is, and the friend's text is the class's |
| `AdlNamespace { ns }`, `B = { uref(b) : b ∈ bringers(ns) }` | `adl_ns(f, B)` | `f ∈ B`; or `f` is constant and some member of `B` is constant |
| `Ordinary { scope, udir: None }`, `scope` a function (block scope) | never | always: the declaration is in the holder's own text |
| `Ordinary { scope, udir: None }`, `f` is `fixed` | `ord_ns(fixed, h)` | **`scope` is the translation unit, or a namespace whose path is `to` or a proper prefix of `to`** (it encloses the holder post-image whichever side it lands on); or `h` is constant |
| `Ordinary { scope, udir: None }`, `f` under the root | `ord_ns(f, h)` | `f == h`; or both constant |
| `Ordinary { scope, udir: Some(D) }`, `d = uref(D)`, `f` is `fixed`, `scope` passes the bold test | `ord_ns(d, h)`: the directive stands in for the found declaration, because only the directive and the holder can part | `d == h`; or both constant |
| `Ordinary { scope, udir: Some(D) }`, otherwise | `ord_udir(f, d, h)` | `f`, `d`, `h` all constant, or all one unit |

- **A row with one always-alive route is not written** (F1 §3.2). Otherwise the row is its written routes.
- `bringers(ns)` empty (Kiln A1 broken): `lookup_unknown`.
- The bold test is the only place the migration rule (`from`, `to`) is read. It is a comparison of namespace paths, the same mapping the `existing` fact uses. It is Amendment A3 made exact, and its three cases are proved: `v6_post` (root at global scope, found at global scope: exit 0 after the holder moves), `v6m_post` (`outer::legacy => outer::acme`, found in `outer`: exit 0), `v6n_bad` (`outer::legacy => acme`, found in `outer`: exit 3, so the row is written and the holder stays).
- A `fixed` directive at file scope with a `fixed` holder (`using namespace llvm;` in a `.cpp`, a use in a file-scope function) and a found declaration under the root gives `ord_udir(f, fixed, fixed)`: `f` stays unless an ADL route is alive. Sound, since U1's pairing is not credited (F1 §3.3; `v10_bad` exits 3, `v10_design` exits 0). In the census every operator row of that shape also has an ADL route (147 of 147), so the cost is expected to be near zero; P3 counts it.

### 2.5 Holders that are not keyed units

- Content-keyed or `Holder::Text` holder, row has an ADL route: the ordinary routes are **dropped** from the row (a stricter disjunction; sound) and it is written ADL-only, with no holder.
- Same holder, no ADL route: an `unkeyed` entry at the row's site (as WJ2 does), `h = pinned`; a site with no valid location: `lookup_unknown`.
- Kind 7's invariant holds: `holder` present iff an `ord_*` route is written.

### 2.6 Fail closed (`lookup_unknown`, the extract fails)

1. A route set that is present and not `ROUTES_COMPLETE`.
2. `how ∈ {Adl, Both}` (after `default_how`) and no route set, on any of the four tables.
3. A row with an ADL set (`adl.is_some()`: Kiln records one for every call, empty or not) whose `how` is not `Member`, `Qualified`, `Injected`, `Builtin`, and no route set.
4. Role `Operator` or `UdSuffix`, `entity` a non-member function, `how` not `Qualified`, no route set.
5. A token-less row whose translated routes include an `ord_*` route, while Kiln gives no `holder` (main, before WP-3957).
6. A1 broken; a bringer, found declaration or directive at `Holder::Text`.

Rules 2–4 compare Kiln's fields with each other; they decide nothing about C++. They cannot catch K-D1 (a call row with none of the three fields); only Kiln can (§7 item 2).

### 2.7 What is deleted, and what replaces it

| Slip function (review FU, plus main's) | Fate | Replaced by |
|---|---|---|
| `origin()` (PR #81) | never merged | `Route.found` is the shadow, also for specialisations |
| `ns_encloses_for_unqual`, `enclosing_namespace_or_self` (PR #81) | never merged | `RouteKind::Ordinary { scope, udir }` |
| `adl_bringers_of` (PR #81), `adl_partners`, `AdlMiss` (main) | **deleted** | `AdlSet::bringers(ns)` |
| `inline_root`, `enclosing_namespace` (main; ledger row 42, a `kiln-emulation` lint site) | **deleted**; the lint allowance goes with them | Kiln A2 inside `bringers` |
| `is_implicit_adl_name`, I-c (PR #81) | never merged | token-less rows with routes |
| `tie_ordinary_holders`, `tie_using_partner`, `pin_using_decl` (PR #81) | never merged | 2.4 |
| `adl_using_ties` (main; WP-221 coarse tie, ledger row 45); `tie_with_using` | `adl_using_ties` **deleted**; `tie_with_using` moved into `macro_using_ties` (a unit-model tie) | 2.3 `h_ent`, 2.4 |
| WJ2 (`use_ties`/`use_tie`): the ADL-partner block, and the holder tie for a use whose row has a route set | **deleted** | the row's hold (`found: pinned`); a keyless found declaration found by ADL holds one bringer, not every partner |
| WJ2: the rest (non-function names, relative qualifiers, alias ties WK2, the directive tie for rows without routes) | kept | — |
| `member_namespace`, `at_namespace_scope`, `unit_holding`, `holder_of` | kept (unit model) | — |
| `macro_using_ties` (WP-228) | kept if it calls none of the deleted functions; otherwise its caller is rewritten on rows, not on the deleted helpers | — |

A reviewer finding Slip code that computes an associated set, walks a scope chain, matches an entity to a using-declaration's targets, or lists implicit names reports it as FU; it is not fixed in a round, it is removed.

## 3. The classes, and how each closes (Q3)

Each line: the review's repro, Kiln main's row (file in `cxx/`), the hold row 2.3–2.4 give, and clang 19 (pre / the head's wrong image / this design's image).

| Class (name it in briefs) | Repro | Kiln main row | Hold row | clang 19 |
|---|---|---|---|---|
| **TL: token-less selection untied** (WA-1) | R-1 `r1` | `defaulted-cmp-member[0] -> ext::operator== found=legacy::operator== how=adl routes=adl-ns(legacy->legacy::operator==)`, bringer `F` | `h_imp`, `adl_ns(using-decl, [F])` | 0 / 1 / 0 |
| | R-3 `r3` | `range-ne … found=legacy::operator!= how=adl names=operator!=,operator== routes=adl-ns(…)`, bringer `It` | `h_imp`, `adl_ns(using-decl, [It])` | 0 / 1 / 0 |
| | variants `v2` (`get`), `v3` (`begin`/`end`) | `get[0]`, `get[1]`, `range-begin`, `range-end`, each `routes=adl-ns(legacy->shadow)` | same shape | 0 / does not compile / 0 |
| | variant `v4` (defaulted `==` found by **ordinary** lookup) | `routes=incomplete` on main (the Kiln bug of WP-3957) | P1: `lookup_unknown` (2.6 rule 1). P2: `h_imp`, `ord_ns(using-decl, S)` | 0 / 1 / — |
| **VIA: found through a using-declaration, target not respelled** (WA-2) | R-16 `r16` | `'combine' -> ext::combine found=legacy::combine in=legacy::H::v routes=ord(legacy->legacy::combine)` | `h_ent`, `ord_ns(using-decl, H)` | 0 / 1 / 0 |
| | R-17 `r17` | same, `in=legacy::h` | `h_ent`, `ord_ns(using-decl, h)` | 0 / 1 / 0 |
| | R-20 `r20` | `-> ext::combine<double> found=legacy::combine spec=legacy::H<double>::v routes=ord(…)` | `h_ent`, `ord_ns(using-decl, H)` | 0 / 1 / 0 |
| | variants `v11` (ADL-only, outside target), `v12` (target **inside** the root) | `v11`: `how=adl routes=adl-ns(legacy->legacy::combine)`; `v12`: `routes=ord(legacy->legacy::combine)` | `adl_ns(using-decl, [F])`; `ord_ns(using-decl, H)` | 0 / 1 |
| **UDIR: ordinary lookup through a using-directive** (WA-3) | R-8 `r8` | `'\|' … in=legacy::b::H::v udir=legacy::a routes=ord(legacy,udir=legacy::a->legacy::a::operator\|)` | `h_op`, `ord_udir(using-decl, directive, H)` | 0 / 3 / 0 |
| | R-9 `r9` | the same route on `spec=legacy::b::H<ext::E>::v` | `h_op`, same | 0 / 3 / 0 |
| | variants `v5` (two-hop chain), `v15` (the same directive twice; LLVM's `.inc` files), `v10` (file-scope directive, holder outside the root) | `v5`, `v15`: `routes=incomplete`; `v10`: `routes=ord(::,udir=legacy->legacy::operator\|)` | `v5`, `v15`: `lookup_unknown` until Kiln gives the routes (§7 item 4); `v10`: `ord_udir(operator, fixed, fixed)` | `v10`: 0 / 3 / 0 |
| **PERINST: a hold from the definition found set, not the selection** (SR) | `v1_sr`, `v1b` | `'&' -> (builtin) spec=legacy::both<unsigned int> how=builtin routes=none` and `'&' -> … found=legacy::operator& spec=legacy::both<legacy::F> how=both routes=ord(…),adl-ns(…)` | none for the `unsigned` specialisation; `h_op` for `both<F>` | `v1b_design` (template stays, using-declaration and `F` move, only the built-in specialisation exists): 0. `v1_bad` (the `F` specialisation parted from its using-declaration): does not compile |
| | `v9` (never instantiated) | entry `(dependent)` and `def=` only | none | — |

- **PERINST's boundary, stated once:** a template no observer instantiates has no hold. Nothing was selected; verify lists such a site `unwitnessed` (`09` R6b's last sentence already rules this for operators). This is what removes the 41 `MacroBody` pins: `readAtBitAlignment`'s `&` rows are `(builtin)` in every specialisation.
- **Adjacent class, to probe in P1 and report, not to fix there: NONCALL.** `cxx/v13`: a type, and a function named without a call (`int (*p)(double) = pickf;`), found through a using-declaration whose target is outside the root; pre 0, wrong image 2. Kiln records `found=` the shadow and no routes. `09` R2 says such a name is requalified in full by R4 (`::ext::T`). If main writes the wrong image, that is a requalifier defect with its own package; a hold is the wrong tool for a type. For the function half, Kiln is asked for routes (§7 item 5).

## 4. The pin (Q4)

The operator ruled on 2026-12-01 17:44 that Slip follows Kiln main, not release tags; the move to `7445c40de` or newer is **WP-233**, with neon now, and further moves follow at least daily. So release-candidate stability is not weighed here, and this design has no pin package of its own.

- **What the pin must hold, per package:** WP-3885 (routes, bringers, names) for P1: WP-233 gives it. WP-3957 (token-less `holder`, complete `DefaultedCmpMember` routes) for P2 only. The K-D1 fix and §7 item 4a (duplicate directives) before P3's reading of record. **WP-3886 part D is not needed**: §18.15's rows carry routes on main for every construct D asked for (`cxx/r1`, `r3`, `v2`, `v3`; `OperatorCoAwait` exists). Tell Kiln to drop D. Part E is P4's.
- **What waits for WP-3957: P2 alone** (token-less rows with an ordinary route that is not always alive: the `v4` class), and with it P3's reading of record. P1 does not wait: until then those rows are a refusal (2.6 rule 5; rule 1 for `v4` itself, which main reports incomplete), and the six TUs of `census2.txt` have no such row (every token-less row with routes there is ADL or friend); P3's first reading counts them for all of lib/Support.
- **The proofs' commit.** Every dump here is from `0b7742338`, an ancestor of `7445c40de` (42 commits: WP-3900/3901 declaration loci and using-directive holders, 3875, 3893/3894, 3899, 3921–3924; `kiln_ast/src/written_refs.rs` changes by 9 lines, the route recorder not at all). P1's fact goldens are made at the pin WP-233 lands, and its handback lists any row that differs from `cxx/*.kiln-main.txt`: a difference is a Kiln question, not a Slip patch.
- **What WP-233's review should look at for this design:** `innermost_namespace` (WP-3851) and per-opening namespace members (WP-3874, which touches what ledger row 46 stands in for), store formats (PCH 217, image 120). K-D1 shows main has at least one recording hole.
- **Requests** 3885 does not give: §7.

## 5. Packages (Q5)

| # | Package | Who | Starts | Merge needs |
|---|---|---|---|---|
| P0 | **The pin move is WP-233** (Kiln main, `7445c40de` or newer; with neon). Not this design's package; listed because P1 builds on it. | neon; Opus review here | running | its own gate |
| P1 | **Extract `lookup_holds` from routes** (§2), entries, `SpecRef`, `SubstRef`, and token-less rows whose routes need no holder. Deletes per 2.7; ledger rows 42 and 45; spec text §6. | neon, on WP-233's branch from day one; independent Opus review (trusted base); fix rounds from round 2 by an Opus implementer here | now | WP-233 merged; review MERGE; all mutants killed by non-`zz` tests |
| P2 | **Token-less ordinary routes** (2.6 rule 5 becomes the holder read), at a pin holding WP-3957 and the K-D1 fix (the daily pin moves bring them). **The only package that waits for WP-3957.** | neon; Opus review | when the pin holds both | as P1 |
| P3 | **LLVM measure**, lib/Support then lib/IR. | coordinator (the corpus is here) | after P1 for a first reading; the reading of record after P2 | — |
| P4 | **Arrivals** (F1 §4: G-res, H3) on Kiln WP-3886 part E and §18.13.10's search records. A Fable note first: F1 §4 predates the search records. | Kiln, then neon | after P2 | — |
| P5 | *Precision, only if P3 asks for it:* credit U1's pairing for `ord_udir` with a `fixed` directive; mirror a using-declaration on both sides (F1 package 8); note also that P3's `ord_udir` counter cannot see §2.4 design row 6 (a `fixed` found declaration through a `fixed` TU-scope directive, which writes `ord_ns(fixed)` rather than `ord_udir`; pinned by `adl_hold_tu_directive_fixed_found_stays`). | design note first | after P3 | — |

**P1 tests** (permanent, non-`zz`; `relocate_render`, each render + `slip_digest` verify + clang 19 pre and post, plus one **fact-level golden** per fixture asserting the exact `HoldRow`s, so a missing row is seen without a wrong image):

- Every review repro, under the review's policy: `adl_hold_r1_defaulted_eq`, `_r3_range_for_ne`, `_r8_directive_operator`, `_r9_directive_dependent`, `_r16_named_outside_target_class`, `_r17_named_outside_target_fn`, `_r20_named_outside_target_spec`; and the review's zz-only kills: `_r18_a3_bringer_outside`, `_r21_decl_group`, `_r22_ownerless_closure` (`lookup_unknown`).
- This design's variants, from `cxx/`: `v1b` (PERINST: stay the template; the using-declaration is **not** held), `v1_sr`, `v2`, `v3`, `v4` (P1: `lookup_unknown`; P2: held), `v5` and `v15` (`lookup_unknown`; `v15` flips to two `ord_udir` routes when §7 item 4a lands), `v6`/`v6m`/`v6n` (the bold test, three ways), `v7` (both routes: `H` stays, `F` and the using-declaration move; and the `static_assert` holder of 2.5), `v8` (hidden friend: no row), `v9` (no row), `v10`, `v11`, `v12`, and the NONCALL probe `v13` (recorded result, either way).
- F1 §7's tests marked for package 4: `f1`, `f1_control`, `two_enums` (now: `G` stays as `S4Adl`, reported with its witness), `named_adl_using`, `using_from_outside`, `using_type_no_tie`, `directive_ignored`, `directive_ordinary`, `hidden_friend`, `inline_ns`, `enclosing_no_bringer`, `template_arg`, `ttp_bringer` (no refusal now), `split_bringers`, `found_stays`, `rewritten` (R6 and `<` through `<=>`), `spec_row`, `ordinary_only_operator`, `both_routes`, `block_scope_off`, `closure_bringer`, `macro_using`, `incomplete_routes`. PR #81's fixtures are the starting text.
- P2 adds: `v4` held, a range-for `!=` found by ordinary lookup, RangeInc/RangeDeref through a using-declaration, `co_await` through one, each in a template too.
- Neon lists its own variant probes per class (TL, VIA, UDIR, PERINST) in the handback.

**P1 mutants**, each killed by a named non-`zz` test:

| Mutant | Killed by |
|---|---|
| `found` read from `entity` (shadow stripped) | `f1`, `r16` |
| bringers taken from the whole set, not `bringers(ns)` | `enclosing_no_bringer`, PR #81's `multi_ns` fixture |
| `SpecRef` rows skipped | `spec_row`, `r9` |
| token-less rows skipped | `r1`, `r3` |
| the directive dropped (`ord_udir` written as `ord_ns`) | `r8` fact golden, `directive_ordinary` |
| the bold test replaced by "a `fixed` found is always alive" | `v6n` |
| the bold test removed (a `fixed` found always written) | `v6`, `v6m` (stay-set size) |
| requalifier's-row test accepts a shadow | `r16`, `r17`, `v12` |
| incomplete routes read as empty | `v5`, `incomplete_routes` |
| `found_rows()` read again for holds | `v1b` |
| `AdlFriend` written as `adl_ns` | `hidden_friend` |
| `Holder::Text` bringer skipped | `r22` |
| 2.6 rule 2 skipped | a unit test on a hand-built table |
| REF_GROUP holders not read (review R3) | `r21` |

**Stop conditions for neon** (stop, hand back, no patch):
- any need to ask "which declaration would lookup find", "is this namespace associated", "which scope encloses" beyond the bold test of 2.4: a Kiln request, with the repro;
- a Kiln row that disagrees with clang: a Kiln defect, with the repro;
- `lookup_unknown` on a fixture that is valid C++ and not listed above.

**P3 measures.** `llvm => acme`, `include/llvm` and the library owned, release, `-j 8`; no policy, and `stay llvm::FPClassTest`. Report against the review's Q5 table:

| Measure | Expectation (an estimate until measured) | Stop and report if |
|---|---|---|
| extract | 0 `lookup_unknown` once §7 items 2 and 4a are in the pin; before that, exactly the three `.inc` TUs of §0 point 3 | any other (each is a Kiln request or a design gap) |
| stay set, lib/Support, no policy | 484 (the review's no-tie baseline) plus `S4Adl` stayers, each listed with its witness | above 520, or an `S4Adl` stayer whose witness clang does not confirm |
| pins, no policy | 0 from holds (no `MacroBody` over `BitmaskEnum.h`, no `IncludeSplit` over `ADL.h`) | any pin on a unit that is no bringer and no found declaration of a violated row |
| `stay llvm::FPClassTest` | the using-declarations `FPClassTest`'s operators use, and the other bitmask enumerations that use the same ones (F1 §6: at most 4 in Support's reach); `MacroBody` pins on those only | more than 12 over the no-policy set |
| `ord_udir` rows with a `fixed` directive that forced a stay (note: cannot see §2.4 design row 6, which writes `ord_ns(fixed)` for a `fixed` found + `fixed` TU-scope directive) | about 0 | above 25: P5's U1 credit is designed before lib/IR |
| hold rows per blob, fact bytes, fold time | bytes within +10 %, fold within +20 % of main (F1 package 6) | beyond either |
| rounds, wall, peak RSS | rounds ≤ 2; wall and RSS within 10 % of the review's head row (20.2 s, 974 MB) | — |
| verified / mismatch | reported if the end-to-end verify path runs this extract at LLVM scale; the review found it does not today. Then it is reported as "not available", and the fixture tests are the proof. Do not build a second path for it in P3. | — |

lib/IR: the same table, after lib/Support's is accepted.

**The cap.** P1 gets **two** fix rounds. A third FIX verdict, any wrong answer in a class §3 names (TL, VIA, UDIR, PERINST), or any FU finding that a round "fixed" instead of deleting, returns the unit to a Fable revisit before more work. P2 follows the standing triggers.

## 6. Spec text (Q6)

### 6.1 `spec/migrate.md` §2.2, kind 3: replace the WP-221 paragraph

Replace the paragraph that begins "…function template into namespace `N` holds, at each of its spans, the unit of every class and enumeration…" through "…It is removed by the design that reads Kiln's `AdlSet::namespaces()` for it." with:

> **Using-declarations and lookup (WP-P1, design 227r).** A namespace-scope using-declaration is tied to nothing by its position. What must stay on its side is decided per use, from the route by which lookup found it: fact kind 7 (`lookup_holds`), below.

### 6.2 Same section, WJ2: replace from "Also: for argument-dependent lookup (`how` `Adl` or `Both`), the unit holding each associated class…" through "…that attribution is Slip's (ledger row 42)." with:

> A use whose Kiln row has a lookup-route set (`spec/ast.md` §18.16: an unqualified call, an operator, a literal operator, a token-less selection) is **not** tied here: its hold row (kind 7) names the keyless unit as `found: pinned`, and the fold keeps one bringer or the holder with it. WJ2 ties the holders of the other uses (names that are not functions, relatively qualified names) as before.

and replace the fail-closed paragraph's three ADL clauses ("argument-dependent lookup (`Adl` or `Both`) found the keyless unit and Kiln recorded no associated set … (WP-217 fix round 1, N-3).") with:

> The extract fails closed (`lookup_unknown`) under the six rules of kind 7's "Extraction". The N-3 over-refusal is gone: a use found both through a using-directive and by ADL has both routes.

### 6.3 Kind 7: add after the invariants

> **Extraction (WP-P1, design 227r).** The extract writes kind 7 from Kiln's written-reference tables only: entries, per-specialisation rows (`specs()`), substitution rows and token-less selections, each with its route set (`routes`, `spec_routes`, `subst_routes`, `token_less_routes`; `spec/ast.md` §18.16) and its ADL set's bringers. It performs no lookup and reads no definition-context found set.
>
> - *Rows.* A row whose route set is complete and non-empty gets a hold unless it is a named call in editable text outside a macro body, `how` `Unqualified` or `Both`, every route's `found` a declaration of the entity itself, and the entity a keyed unit under `from` (`09` R2–R6a and R9 decide it). Classes: `h_op` (role `Operator`, `UdSuffix`), `h_imp` (token-less), `h_ro` (read-only text or a macro body), `h_ent` (a route found a using-shadow, or the entity is keyless, a hidden friend or outside `from`), `h_dep` (a per-specialisation or substitution row found by `Adl` alone), `h_named` (an entry found by `Adl` alone); the first that applies.
> - *Units.* `found` is the unit of the declaration lookup returned (a using-shadow's using-declaration); bringers are `AdlSet::bringers(ns)`; the holder is the entry's (`holders`, `enclosing`), the pattern entry's for a per-specialisation or substitution row, and the token-less row's `holder`. A declaration outside `from` is `fixed`, a keyless unit `pinned`, a content-keyed holder `pinned` with an `unkeyed` entry at the site (when the row has an `adl_ns` route its ordinary routes are dropped instead and it has no holder).
> - *Routes.* `AdlFriend` and a block-scope `Ordinary` route are always alive. `AdlNamespace { ns }` is `adl_ns(found, bringers)`. `Ordinary { scope, udir }` is `ord_ns(found, holder)` or `ord_udir(found, directive, holder)`; when `found` is `fixed` it is always alive iff `scope` is the translation unit or a namespace whose path is `to` or a proper prefix of it, and with a directive it is then `ord_ns(directive, holder)`. A route whose units are all constant (`fixed`, `pinned`) or all one unit is always alive, as is an `adl_ns` route whose `found` is one of its bringers. A row with an always-alive route is not written.
> - *Fail closed* (`lookup_unknown`): (1) a route set that is not complete; (2) `how` `Adl` or `Both` with no route set; (3) a call (an ADL set is recorded) not found as a member or by a qualified name, with no route set; (4) an `Operator` or `UdSuffix` row selecting a non-member function, not qualified, with no route set; (5) a token-less row needing a holder that Kiln does not give; (6) an associated namespace with no bringer, or a bringer, found declaration or directive that no declaration holds.
> - *Boundary.* A template that no observer instantiates has no row; verify lists its sites `unwitnessed`.

### 6.4 Ledger (`docs/requests/kiln-workarounds.md`)

- **Row 42:** delete the row. Add to "Deleted and renumbered rows": "Row 42 (which associated entity brought each namespace of an ADL set) was deleted by WP-P1: Kiln WP-3885 records it (`AdlSet::bringers`, `spec/ast.md` §18.16.2) at the pin WP-233 set; `adl_partners`, `inline_root`, `enclosing_namespace` and the `kiln-emulation` allowance are gone; `adl_hold_enclosing_no_bringer`, `adl_hold_inline_ns` and `adl_hold_ttp_bringer` hold its cases, and the `Unattributed` residue is closed (a template template argument is a bringer)."
- **Row 45:** delete the row. Add: "Row 45 (F1: the coarse tie of a using-declaration to every class of its namespace) was deleted by WP-P1: holds are read from Kiln's routes (`spec/migrate.md` §2.2 kind 7, 'Extraction'). PR #81 (WP-227, the use-driven interim) was closed unmerged after its review (WA-1 to WA-3); its repros are `adl_hold_r1…r20`."
- **Row 44 (G-1, mangled names) is not touched by this design.** F1's "rows 42 and 44" used the numbering before WP-217-I's row; the F1 row is 45 today.
- No new row: P1 adds no workaround. If P1 lands before WP-3957, 2.6 rule 5 is a refusal, not a stand-in, and needs none.

## 7. What goes to kiln-helper now

Each item is self-contained. Dump with `-fsyntax-only -fkiln-dump-written-refs`; "main" is `0b7742338`.

1. **WP-3957 (in flight): confirm scope, and one repro.** Slip needs, per token-less row, `holder` by §18.3's rule (for a per-specialisation row: the holder of the pattern), and complete routes for `DefaultedCmpMember` found by ordinary lookup. Repro (main prints `routes=incomplete`; expected `routes=ord(legacy->legacy::operator==)` and `in=legacy::S::operator==`):
   ```cpp
   namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr bool operator==(E, E) { return true; } } }
   namespace legacy { using ::ext::ops::operator==; struct S { ext::E f; bool operator==(const S &) const = default; }; }
   int main() { return legacy::S{ext::ex} == legacy::S{ext::ey} ? 0 : 1; }
   ```
2. **K-D1, defect, critical (blocks Slip's LLVM run).** A per-specialisation row of an unqualified call has no `how`, no ADL set and no routes, while the same call in the trailing return type has all three. It needs two overloads of the callee. `-std=c++17` and `-std=c++20`:
   ```cpp
   namespace ext { template <class T> struct A { T a[2]; constexpr T *begin() { return a; } constexpr const T *begin() const { return a; } };
     template <class C> constexpr auto begin(C &c) -> decltype(c.begin()) { return c.begin(); }
     template <class C> constexpr auto begin(const C &c) -> decltype(c.begin()) { return c.begin(); } }
   namespace legacy { namespace adl_detail { using ext::begin;
     template <class R> constexpr auto begin_impl(R &&r) -> decltype(begin(static_cast<R &&>(r))) {
       return begin(static_cast<R &&>(r));
     } } }
   int main() { ext::A<int> v{{0, 1}}; return *legacy::adl_detail::begin_impl(v); }
   ```
   Main: line 5's row is `'begin' -> ext::begin<ext::A<int>> found=legacy::adl_detail::begin spec=…begin_impl<ext::A<int> &> how=both … routes=ord(legacy::adl_detail->legacy::adl_detail::begin),adl-ns(ext->ext::begin)`; line 6's row is `'begin' -> ext::begin<ext::A<int>> found=legacy::adl_detail::begin spec=…` and nothing more. Expected: line 6 as line 5. With one overload both are right. In LLVM: `llvm/ADT/ADL.h:29` and `:37` for `std::array` arguments (`llvm::adl_begin(a)` on a `std::array<unsigned long, 1>`). Please also add the invariant to `routes_and_bringers_satisfy_invariants`: every row of an unqualified call that selects a non-member function has a route set (so a hole of this kind fails Kiln's accounting test, since a client cannot see it).
3. **Request: a route set is present on every row §18.16.1 puts in scope, and absent otherwise, as a stated contract.** Today `routes_complete(id)` is false both for "incomplete" and for "no set", and `route_set_id` is `None` both for "out of scope" and for a hole like item 2. Slip treats `Some` + incomplete as a refusal and `None` as "not a lookup of this kind"; it needs the spec to say that is right (§18.16.1), or a three-valued read (`NotInScope | Complete | Incomplete`). No repro beyond item 2.
4. **Request: complete routes where §18.16.4 fails closed today. (a) is critical: it fails three lib/Support TUs.**
   - **(a) Several directives that each reach the declaration on their own** (the same namespace nominated twice is the common case: a `.cpp` and the `.inc` it includes both say `using namespace llvm;`). Expected: one `Ordinary` route per directive; no format change. Repro (main: both rows `routes=incomplete`; expected `routes=ord(::,udir=legacy@2:1->legacy::f),ord(::,udir=legacy@3:1->legacy::f)`, and the same two plus `adl-ns` for `!=`):
     ```cpp
     namespace legacy { struct S { int v; }; constexpr int f(int x) { return x; } constexpr bool operator!=(S a, S b) { return a.v != b.v; } }
     using namespace legacy;
     using namespace legacy;
     int g() { return f(1) + (S{1} != S{2}); }
     ```
     In LLVM 19.1.7: `lib/Support/Unix/Process.inc:63` (`toDuration`), `Unix/Signals.inc:529` (`format`), `Unix/Program.inc:233` (`!=` on `StringRef`); 10 rows.
   - **(b) Chains of two or more directives.** Give `Ordinary` the whole path (every directive on it). Not seen in lib/Support; it will matter on the operator's codebase. Slip's fact format takes one directive per route today; say when this lands so the format follows. Repro (main: `routes=incomplete`; expected one route naming both directives, `legacy::b`'s and `legacy::c`'s):
     ```cpp
     namespace ext { enum E : unsigned { ex = 1, ey = 2 }; namespace ops { constexpr E operator|(E, E) { return E(0); } } }
     namespace legacy { namespace a { using ::ext::ops::operator|; } namespace c { using namespace a; }
       namespace b { using namespace c; struct H { int v = int(unsigned(ext::ex | ext::ey)); }; } }
     ```
5. **Request, low priority: routes for an unqualified function name that is not a call** (address of, an initialiser of a function pointer, an overload set passed as an argument). Main records `found=` the shadow and no routes:
   ```cpp
   constexpr int pickf(double) { return 1; }
   namespace ext { constexpr int pickf(double) { return 0; } }
   namespace legacy { using ::ext::pickf; struct H { int (*p)(double) = pickf; }; }
   ```
   Row today: `expr 'pickf' -> ext::pickf found=legacy::pickf in=legacy::H::p`. Expected in addition: `routes=ord(legacy->legacy::pickf)`.
6. **WP-3886: drop part D, keep part E, and E is next after 3957 for Slip.** §18.15's token-less rows with §18.16's routes already are part D (checked on main: `range-begin`, `range-end`, `range-ne`, `get[i]`, `defaulted-cmp-member`, `operator-co-await` exists). Part E (the ordinary stop set and `ORD_OUTER_CLEAR` on `Operator`, `UdSuffix` and token-less rows, built-in selections included) is what Slip's arrival guard needs. Repro, where the row is `'+' -> (builtin) … routes=none` and nothing says that `legacy::in` declares `operator+` and `legacy` declares another:
   ```cpp
   namespace ext { enum E { a }; }
   namespace legacy { constexpr int operator+(ext::E, long) { return 7; }
     namespace in { struct Z {}; constexpr int operator+(Z, int) { return 0; } constexpr int u() { return ext::a + 1; } } }
   ```
   Moving `Z` and its operator out of `legacy::in` while `u` stays reveals `legacy::operator+` to `u` (clang 19: ambiguous).
7. **For information:** Slip now follows Kiln main (WP-233, at least daily). Say in the channel when WP-3957 and item 2 are on main, with the commit; Slip's P2 starts at the next pin move after that. The proofs above were dumped at `0b7742338`.
