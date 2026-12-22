# Design 253r3: P0 trusts a declaration only through its own written name (Fable, 2026-12-03 15:28 ET)

Third revisit of WP-253's walk. It amends design 253r2 (`docs/design/notes/253r2-p0-sound-boundary.md`); where the two differ, this note wins. Everything of 253r2 not named here stands (C1, C3, C4, the reader, the contest kinds, the pins).

Read: the brief; the round 3 findings; 253r2 whole; `requalify/rows.rs`, `world.rs`, `mod.rs` and `spec/migrate.md` §11 at `927dd362c`; WP-253 "Fix round 2"; the probes `review-probes/253r2`; Kiln `origin/main` `5fcad9014` (`spec/ast.md` §4, §18.3, §18.16; `Ast::prev`, `lexical_ctx`, `shadow_using`, `enclosing_namespace`).

Ran: 39 clang++-19 programs of my own in `253r3-cxx/` and the reviewer's 30 in `253r3-cxx/review/` (`sh 253r3-cxx/run.sh` rewrites `253r3-cxx/RESULTS.txt`), and a read-only count over the LLVM corpus (`253r3-cxx/np1.py`). Built nothing; ran no Slip or Kiln code. What I say about Kiln's answers is its spec text and API comments (§12).

## 0. Decisions

1. **WA-E is one instance of a class with four members.** The class is: *P0 reads through a declaration that lookup sees through, without walking that declaration's own written name.* The members:
   - a using-directive whose nominee is outside the root (WA-E, e1, e5);
   - a namespace alias whose target is outside the root (e2);
   - **a using-declaration's shadow, whose declarator is never read** (new: `s1` binds another overload silently, `s2` reads another variable);
   - **a found declaration that is not written in its own namespace, whose lexical side is read as the side lookup finds it on** (MF-P1's shape, and new: `p3` rebinds silently through a friend redeclaration, `p5` compiles and declares a new function).
2. **The rule (§2): no view, liveness or side is concluded from a resolved entity.** A view comes only from a walk. A see-through declaration is alive only by its own written name. A side comes only from text written in the entity's own namespace. `Ast::resolve_alias` leaves `rows.rs`, and a test keeps it out.
3. **WA-E's fix is "always `denotes`", and that is the whole fix for directives and aliases** (§3). The "outside the root" arm is deleted in both places; `denotes` is defined for every alias and written directive. The table is in §3.
4. **A using-shadow is trusted only when its using-declarator's own outcome keeps its entity** (§4): `keep`, or an edit (`reroot`, `spell`) at a site Slip can write. Otherwise the name through it is `unseen (shadow_dead)`.
5. **`unseen (placement)` for a file-scope definition is sound and is the wrong answer; no new Kiln record is needed** (§5). The side of a found declaration is θ: its own π when it is written in an opening of its own namespace, else the θ of the declaration it redeclares (`Ast::prev`). On LLVM `lib/` this is about 2,000 functions and at least 1,350 names that would otherwise be refused. The placement check stays as the fail-closed guard and stays reachable (`p6`).
6. **Step disagreement is `unseen (step_disagree)`, never the direct spelling** (§6). The combination of a step's routes is a total function with a fixed order. One residue remains and is not silent: a direct spelling can meet an alias the written name never walked (`q1`); the judge rejects it, and the cure is the fold's alias retarget (WP-245).
7. **Kiln: two confirmations with conformance tests, no new record** (§10).

## 1. The evidence

All in `253r3-cxx/`; `RESULTS.txt` holds clang 19's answers. `legacy` moves to `acme`. "Keep" is the image with the name unedited. "DEP" marks a read-only dependency's line (it stays).

| Proof | Shape | Result |
|---|---|---|
| `review/e1`, `e2`, `e5` (WA-E) | directive or alias in the root whose target reaches a namespace outside the root through a root alias on the other side | pre 1; keep **2, silently**; `x::v` 1 |
| `d5` (new) | the same, the root alias reached through a using-directive inside the root (DEP) | pre 1; keep **2, silently** |
| `d6` (new) | the same, the root alias inside an inline namespace of the root (DEP) | pre 1; keep **2, silently** |
| `d8` (new) | the same, the directive at block scope in a moving function | pre 1; keep **2, silently** |
| `d1`, `d2`, `d7` (controls) | target names the outside namespace directly; through an alias outside the root; through `legacy::AL` with `AL` staying | keep: same value |
| `s1` (new) | `using a::f;` in a moving opening, `a::f(int)` staying, `a::f(long)` moving; `f(1)` through the shadow | pre 1 (`f(int)`); keep **2 (`f(long)`), silently** |
| `s2` (new) | `using AL::v;` in a moving opening, `AL` a staying root alias; `v` through the shadow | neither edited: **2 for 1, silently**. Declarator spelled `x::v`, `v` kept: 1 |
| `s3` (control) | `using legacy::a::T;` outside the root, `T` moving | declarator rerooted, `T` kept: same value |
| `review/h6`, `h6b` (MF-P1) | `int legacy::f() {}` at file scope is the found declaration of later names | keep: ill-formed |
| `p1`, `p4`, `p7` | the same, with θ's answers (`reroot`, `keep`); a definition in the enclosing namespace's opening; a template and a class | same value |
| `p2` | `f` declared by a dependency, defined at file scope by an owned file, called by a mover | keep: ill-formed. `legacy::f()`: same value |
| `p3` (new) | a moving class with `friend int f();` redeclaring a staying `legacy::f`; a global `::f`; a later `f()` in the moving opening | pre 1; keep **9 (`::f`), silently**; `legacy::f()` 1 |
| `p5` (new) | `int f();` at block scope in a moving function, `legacy::f` staying | keep: **compiles**, declares `acme::f`, the link fails. `legacy::f()`: 1 |
| `p6` | enumerators of `enum legacy::E : int { A };` written at file scope | keep: ill-formed. The placement check's permanent parsed case |
| `review/h1` (SF-H1) | a namespace and an alias of it in an inline namespace, the alias moving and denoting `S` | direct and keep: ill-formed (ambiguous). Alias retargeted: ok |
| `q1` (new) | `h1`'s declarations, the name written in a **staying** holder: its walk dies at a `need` and never compares routes | direct: ill-formed (ambiguous) |
| `q2` (lemma E) | two aliases of one namespace outside the root, one dead as written | keep: ill-formed (ambiguous). Not silent |

Not verified against Slip or Kiln: whether the fold's holds (`FriendTies`, WP-234) keep `p2`, `p3`, `p5` from ever reaching P0, and whether Kiln's `found` after a friend redeclaration is the friend. The rule of §5 does not depend on either.

## 2. The class and the invariant (Decide 1)

### 2.1 Terms

- **See-through declaration.** A declaration lookup passes through to reach something else: a namespace alias, a written using-directive, a using-shadow. (An inline namespace step and the implicit directive of an unnamed namespace are passed through too; they have no written name and stay transparent.)
- **Its own written name.** The rows the declaration holds (`enclosing`, Kiln §18.3): the alias's or directive's target (`denotes`, 253r2 §3), the using-declarator (`carried`, §4).
- **Resolved entity.** What Kiln computed a name or declaration to mean in the pre-image: `Ast::resolve_alias`, `using_target`, `strip_shadow`, `first`, a row's `entity`, the namespace a target resolves to.

### 2.2 The invariant

> **RQ-23.** P0's outcome for a written name is a function of the events of its own components' routes, and of facts obtained by walking the written names of the see-through declarations on those routes. No view (`cur`), no liveness and no side is concluded from a resolved entity.

In three checkable parts:

- **I-1. Views come from walks.** `cur` changes at exactly four places: the start; the root's own name; a route whose **found declaration is itself a namespace** outside the root (`cur := Out`); `denotes(d)`. There is no fifth. In code, `Event::Enter` carries a `View`, whose only constructors are `View::walked` (called in `denotes`) and `View::outside_namespace` (called in the `DeclKind::Namespace` arm of `route_events`).
- **I-2. A see-through declaration is alive only by its own written name.** Alias and written directive: `need(π(d))` and `denotes(d)`, the end of `W(T, S)`, alive only. Using-shadow: `need(π(s))` and `carried(s)` (§4).
- **I-3. Sides come from text in the entity's own namespace.** `need` and the direct spelling read θ (§5), never the π of a declaration written outside its namespace.

What may still read a resolved entity, and why each is safe:

| # | Read (in `rows.rs` at `927dd362c`) | Verdict |
|---|---|---|
| 1 | `enters` 856–866: resolved target outside the root → `Out` (253r2 §2.2 lines 80, 87; spec 2908, 2915) | **Wrong (WA-E). Replace with the walk** (§3) |
| 2 | `denotes_inner_namespace` 838–850: an alias is exposed only if its **resolved** target is a non-root namespace under the root (253r2 §2.4; spec 2716, 2729) | Sound by lemma E, but a resolved read with a proof nobody can lint. **Replace:** every alias found on an exposed step is exposed. Cost: `step_paths` for an alias of the root or of an outside namespace reached through a written directive in a qualified lookup from `M`; I expect 0 |
| 3 | `route_events`, the default arm: a using-shadow gets `need(π)` only (253r2 §2.5: "its declarator is its own written name") | **Wrong (`s1`). Add `carried`** (§4) |
| 4 | `need` 824–834 and `anchor_found` 504–512: `world.side(f)` of the found declaration; `mod.rs` 340 the same for contest keys | **Wrong for a declaration not written in its namespace (`p3`, `p5`); refuses needlessly for `h6`. Replace with θ** (§5) |
| 5 | `route_events`, the `Namespace` arm: the found namespace's path gives `Root`, `Enter(Out)` or nothing | Kept. It is the found declaration of the component being walked, not a target. Proof: lemma N |
| 6 | `enters` 858 and `denotes_walk` 891–894: resolved target is not a namespace → `alias_dead` | Refusal only. **Replace** with the same test on the target's terminal row (`is_step` of its found declarations), so `resolve_alias` leaves the file |
| 7 | `is_unnamed_namespace_directive`: `using_target` of an `IMPLICIT` directive | Kept. Identifies Kiln's implicit directive; no view follows from it |
| 8 | `routes_of` 722: `first(strip_shadow(f))` | Kept. A key into Kiln's per-candidate record; the route's found declaration stays `f` |
| 9 | `is_step`, `anchor_of`, `classify` (L), `found_decls` (`found`, else `entity`) | Kept. The kind of the component's own found declaration; structure, not a view |
| 10 | `anchor_found.views` (`enclosing_namespace` of the found declaration) for `spell_<s> V` | Kept, with θ for the side. T1's second clause is about the found declaration, whatever the written route was |
| 11 | `rooted` 1056–1074 (macro-body pins) | Kept. Not an outcome: it only chooses pins, and reads the leader's own found declaration. A miss leaves a refusal uncured, never an image wrong |
| 12 | the walk's start: `π(holder)` (lexical), also in `denotes_walk` | Kept. For a holder written outside its namespace the start is `Out`, where every `need` under the root dies: the direct spelling, never a wrong `keep` (253r "Not changed"). K2 may start at θ of the holder's own entity; that is not this round |

**Lemma N (a found namespace outside the root).** Let a component's route be alive and its found declaration be a namespace `N` outside the root. In the image the same lookup finds `N`. *Qualified* in a view under the root: `N` is not a member of a namespace under the root, so the route has a written directive step, whose `need` and `denotes` passed, and `N` is found in what that step denotes. *Unqualified:* `N` was found in a scope outside the root, which A-parent leaves unchanged, or through a directive step as before; what a view under `--to` holds is a subset of what the root held, so nothing new hides `N` (a resident of `--to` is the judge's, 195-K §1.3). So `cur := Out` is right.

**Lemma V (a namespace under the root needs no check of its own).** A found namespace under the root changes nothing and has no `need`; its view is `cur`, and the view may not exist in the image (`using namespace x;` in a moving opening when all of `legacy::x` stays). No outcome depends on it until a later `need(p)` holds with `p == cur`, and a declaration with θ or π equal to `cur` written inside that namespace (a member, an alias, a directive, a shadow) is what makes the view exist. A name that ends at the namespace with no `need` has no outcome (`prefix`); the fold decides it.

**Lemma E (why an alias of an outside namespace needed no exposure, kept for the record).** A second, unrecorded route of the same lookup finds a declaration that denoted the same namespace before. In the image it is gone (its `need` fails), or still denotes it, or is dead as written and denotes another namespace; the last makes the lookup ambiguous (`q2`), which is ill-formed, and the dead declaration's own target is `none` at its own site. Never silent. Row 2 above no longer relies on this.

### 2.3 How it is enforced

- **A source test, `rq_inv_rows_reads_no_resolved_target`** (in `slip_refactor`'s lib tests): the text of `requalify/rows.rs` holds `resolve_alias(` 0 times, `using_target(` exactly once (row 7) and `strip_shadow(` exactly once (row 8), outside its `tests` module. The test's comment names RQ-23 and this table. A change that needs another read changes the count and must argue it in review.
- **The type:** `Event::Enter(View)` with the two constructors of I-1, in a private module so that `rows.rs` cannot build a `View` from a `Side`.
- **A parsed matrix, `rq_inv_dead_written_name_never_keeps`:** see-through kind (namespace-scope directive, block-scope directive, alias, alias of alias, using-declarator) × how its name reaches the target (a root alias on the other side, a using-directive in the root on the other side, an alias in an inline namespace of the root on the other side) × target (outside the root, under it). Each cell asserts the dependent name is neither `keep` nor `reroot`; each kind has one control cell with the reach on the holder's side, asserting `keep`. Sources: `e1`, `e2`, `e5`, `d5`, `d6`, `d8`, `s1`, `s2` and their controls `e3`, `d1`, `d2`, `d7`, `s3`.
- **Mutants** (§9): the shortcut restored in each arm, `carried` always true, θ replaced by π.

## 3. WA-E: `denotes` for every alias and directive (Decide 2)

`enters` is deleted. `denotes(d)` is defined for every namespace alias and written using-directive, wherever its target lies:

```
T := the name whose rows d holds (role ns-alias or using-directive)
no rows; a cycle; T's terminal row found something that is not a namespace or alias   → unseen (alias_dead)
w := W(T, S), started at Out if T follows `::`, else at π(d)
w is Alive{cur}                                                                       → cur      (Out, S or M)
w is Dead                                                                             → unseen (alias_dead)
w is Unseen(c)                                                                        → unseen (c)
```

Is "always call `denotes`" enough? **Yes, for aliases and directives.** `W(T, S)` alive is T1 for the target name: every component of `T` is found in the image through the same declarations, so `d` nominates or names the same namespace, and the walk's last `cur` is its view. The reviewer's mutant FIXE is this change. The other two members of the class (§4, §5) are not reached by it.

What `denotes(d)` gives, by how `T` is written. `h` is π(d); "other side" means a side under the root that is not `h`.

| # | `T` as written | Events of `W(T, S)` | `denotes(d)` | Proof |
|---|---|---|---|---|
| 1 | a namespace outside the root, by its own name: `x`, `::x`, `q::x` | `Enter(Out)` at each | `Out` | `d1` |
| 2 | through an alias declared outside the root: `AL`, `::AL`, `q::AL` | `need(Out)`; then `denotes(AL)` | what `AL` denotes | `d2` |
| 3 | through a root alias found unqualified or relatively, the alias on side `h` | `need(h)` holds; `denotes(alias)` | what the alias denotes (`Out` for `= ::x`) | `review/e3` |
| 4 | the same, the alias on the other side | `need` fails | `unseen (alias_dead)` | `e1`, `e2`, `e4`, `d8` |
| 5 | through the root's name, the alias staying: `legacy::AL`, `::legacy::w::AL` | `Root` sets `S`; `need(S)` holds | what the alias denotes | `d7` |
| 6 | the same, the alias moving; or `w::AL` from a staying holder with `legacy::w::AL` moving | `need(M)` fails from `S` | `unseen (alias_dead)` | `e5` |
| 7 | the leader found through a written directive `d2` in the root | `need(π(d2))`; `denotes(d2)`; `Shift` if π(d2) is `M` and it denotes `S` | dead (`alias_dead`) when π(d2) is the other side or on `Shift`; else continues | `d5` |
| 8 | the leader found through an inline namespace of the root | the inline step is transparent; the found alias's `need` decides, as rows 3 and 4 | as rows 3, 4 | `d6` |
| 9 | a non-root namespace under the root, relative or through the root (253r2 §3, unchanged) | nothing, or `Root` | `h` (relative), `S` (through the root) | 253r2 `a1`, `p11` |
| 10 | the root: `legacy`, `::legacy` | `Root` | `S` | 253r2 |
| 11 | a splice (Kiln records no target rows), a cycle | — | `unseen (alias_dead)` | — |
| 12 | any `T` with a component whose record is incomplete, exposed from `M`, or whose routes disagree (§6) | `Unseen(c)` | `unseen (c)` | — |

A name through `d` then walks as in 253r2: `need(π(d))`, `Shift` (only when `denotes(d)` is `S` and π(d) is `M`; `Out` never shifts, because the nominated names appear in the same scope outside the root before and after), `cur := denotes(d)`. With `denotes(d)` unseen the name is `unseen` with that cause.

L1 (253r2 §2.4) is unchanged: from `S` or `Out` no alive walk reaches `M`.

## 4. Using-shadows: `carried` (Decide 1, member 3)

A using-declaration is the one see-through declaration whose own name has an anchor, so P0 already gives that name an outcome at its own site. That outcome says whether the shadow still denotes its entity in the image:

```
carried(s), for a using-shadow s found on a route:
  u := the using-declaration that introduced s            (Kiln `Ast::shadow_using`)
  U := the name whose rows u holds, terminal role using-decl
  no such name, or more than one                          → false
  o := P0's outcome for U (this section's own table; memoised; in progress → false; no holder → false)
  o is keep                                               → true
  o is reroot or spell_<s> V, and U has a claim site      → true     (class D, tier 0, owned)
  otherwise                                               → false
```

- A route whose found declaration is a using-shadow: `need(π(s))`, then `carried(s)`, else the component is `Unseen (shadow_dead)`.
- **Why an edit counts here and not for an alias.** `reroot` and `spell` of a using-declarator keep its entity (T1 at the declarator's own site), and the shadow's place and π do not change, so the walk of a name through it is the same walk. A respelled alias or directive target can change the **view** it denotes, and every name through it would need a new walk; that stays "alive as written only" (253r2 decision 3).
- **`false` cases.** `split` (`s1`: the declarator's overloads are on two sides, so the image's using-declaration brings only one side's); `view_split`; `none`; `unseen` of any cause; a declarator that needs an edit and cannot be written (a macro's, a read-only file's).
- **Volume.** `using llvm::StringRef;` inside `namespace clang` and every name through it: the declarator is `reroot` with a site, so `carried` is true and nothing changes for them. `shadow_dead` should be near 0; it is a census cause like the others.
- **`using enum`.** Its shadows have no row of role `using-decl` that I can confirm from Kiln's spec, so `carried` is false and the enumerator through it is `unseen (shadow_dead)`. Fail closed; K-l asks. (Superseded by WP-580: Kiln records the row, and the shadows are carried.)
- **Block-scope and class-scope shadows** are class L (found in a local scope) and are not walked. That is sound without `carried`: the using-declarator is held by the same function or class, so a refusal of the declarator refuses the unit that holds the dependent name.
- **A-applied (new assumption, K2's to keep).** `carried` with an edit assumes the edit is written. When WP-249 declines a using-declarator's claim (a contest, a refusal), it must refuse every name whose route holds that declaration's shadows in the same round. K1 writes no claim, so nothing is unsound today. Carried to WP-249 (§7 item 9).

## 5. The side of a found declaration: θ (Decide 3; MF-P1, N-P1)

### 5.1 What is wrong

π is lexical (`spec/migrate.md` §11.2 rule 3). Lookup does not find a name where one redeclaration is written; it finds it in the views of its namespace where the entity is **introduced**. Kiln's found declaration is "the visible declaration as lookup returned it" (§18.16.4), which since WP-4142 is the latest redeclaration, wherever that is written:

| Found declaration | π today | Today's outcome | Right |
|---|---|---|---|
| `int legacy::f() {}` at file scope (`h6`) | `Out` | `unseen (placement)`: sound, refuses a correct name | the side of `f`'s declaration in `legacy` |
| `friend int f();` in a moving class, `legacy::f` staying (`p3`) | `M` (the class's) | `keep` from a mover: **silent rebind** | `S` |
| `int f();` at block scope in a mover, `legacy::f` staying (`p5`) | `M` | `keep`: compiles, new entity | `S` |
| `int a::f() {}` in an opening of `legacy` (`p4`) | the opening's | right when H holds | the same |

The placement check catches only root against outside. Two sides under the root pass it.

### 5.2 The rule

```
θ(d), for a found declaration d that is not a namespace, an alias or a using-shadow:
  in_context(d):  L := the first lexical context of d that is not transparent
                       (Kiln `is_transparent`: a linkage specification, an `export` block, an unscoped enumeration);
                  L is a namespace opening or the translation unit, and
                  `enclosing_namespace(L) == enclosing_namespace(d)`      (L is an opening of d's own namespace)
  in_context(d)                      → π(d)
  else p := Ast::prev(d):   some     → θ(p)
                            none     → π(d)
  more than MAX_CTX links            → none: the component is Unseen (placement)
```

- **The three cases, each a rule of the language.** (1) A declaration written in an opening of its own namespace introduces or redeclares its entity in that opening's view: π. (2) A declaration written elsewhere that has an earlier declaration (a qualified definition at file scope or in an enclosing opening; a friend that redeclares; a block-scope redeclaration) introduces nothing: the name is visible where the earlier declaration made it so. (3) A declaration written elsewhere with no earlier one (a friend's first declaration, a block-scope first declaration, a tag first named inside a class) declares its entity into the innermost namespace enclosing its text, which is π's opening.
- **A trap.** `ctx == lexical_ctx` is not the test: a redeclaration in a reopened namespace has the earlier opening as `ctx` (Kiln §4, `HAS_LEXICAL_CTX`). Compare `enclosing_namespace` of both, which gives the namespace's primary context.
- **The placement check stays**, on θ: θ `Out` while the holding namespace is under the root, or θ `S`/`M` while it is not, is `Unseen (placement)`. Still reachable from parsed input: the enumerators of `enum legacy::E : int { A };` written at file scope are not redeclarable, so θ is their π, `Out` (`p6`). Leave that `unseen`; it is rare.
- **Where θ is read.** `need` of a found entity; `anchor_found.sides`; the contest's found sides (`mod.rs` 340: today a header declaration in one observer and a file-scope definition in another are "one entity on two sides"). **Not** changed: π itself; H (`mod.rs` 337); `in_refused`; the pins; π of a holder, alias, directive or shadow (none is redeclarable).
- **Is this fix-up infrastructure?** No. π is Slip's (it reads the plan). θ composes π with three structural facts Kiln already records for every declaration (`lexical_ctx`, `prev`, `enclosing_namespace`); it runs no lookup and decides nothing Kiln decides. The reviewer's "declaring opening of the found declaration" is exactly `lexical_ctx` of the nearest in-context declaration on the `prev` chain. K-k (§10) asks Kiln to pin those facts with conformance tests, because Slip now depends on them.
- **With θ, `h6`:** `legacy::f` in `u` is `reroot` and `f` in the moving opening is `keep` (`p1`). With `f` declared by a dependency: `keep` and `spell_s legacy` (`p2`).

### 5.3 Volume on LLVM (N-P1), from reading only

`253r3-cxx/np1.py` over `llvm/lib` of the corpus (LLVM 19.1.7): 2,747 `.cpp` files; **2,072** functions defined at column 0 with an `llvm::`-qualified declarator-id (operators and class members excluded), in 880 files; **1,348** later call-like uses of those names in the same file. Each such use is `unseen (placement)` today (a lower bound: it misses variables, uses as a value, and uses through a header included after the definition). Against roughly a million call-like names in the same files that is about 0.1 %, under the census bar; but each one is a refusal that pins a function such as `llvm::isKnownNonZero` to stay, and its callers after it. With θ I expect `placement` at 0 on LLVM. `clang/lib` has none (it does not write `llvm::f(` definitions).

## 6. Step disagreement (Decide 4; SF-H1)

Each route of a component is run from the same `cur` and gives `Alive(view)`, `Dead(death)` or `Unseen(cause)`. The component's result is the first rule that matches:

| # | Routes | Step | Anchor |
|---|---|---|---|
| 1 | some route is `Unseen` | `Unseen`, the first such route's cause (Kiln's route order) | the same |
| 2 | two alive routes left different views | **`Unseen (step_disagree)`** | not compared |
| 3 | some route is `Dead` | `Dead`, the first such route's death | the same |
| 4 | else | `cur :=` the alive routes' one view | `cur` unchanged |

- Total: every list of route results matches exactly one row. `Death::Disagree` is deleted.
- Rule 2 is before rule 3 on purpose. A dead route beside two alive ones that disagree is still a disagreement; no proposal is built on it.
- `h1`: in `h` (moving), `a::gm()` has routes to the namespace (`M`) and to the alias (`need(M)` holds, denotes `S`): `unseen (step_disagree)`. In `u`, `legacy::a::gm()`: `W(·, S)` is dead (the alias's `need(M)` fails from `S`), the name passes the root, and `W(·, M)` disagrees: `unseen` by outcome row 1. `h1b` (the alias stays): unchanged, the direct spelling, which clang accepts.
- **Why not the direct spelling.** It is right for 253r2's `t2` and `ag` and ill-formed for `h1`; telling them apart means deciding whether the second declaration is in the inline namespace set that a qualified lookup of the spelling would search. That is lookup, and Slip does not emulate it. **Why not a retargeted alias.** P0 does not reason through an edit of a view (253r2 decision 3); the retarget is the fold's (WP-245), and `h1_post_retarget` shows it is the cure.
- **Price.** `rq_step_two_declarations_not_keep` (`t2`) and `rq_walk_route_agreement_two_aliases` (`ag`) go from a correct direct spelling to `unseen (step_disagree)`. Disagreement needs an alias or directive that crosses sides beside a second route; I expect 0 on LLVM.
- **Pins** (for WP-249): as 253r2 §2.6. With every declaration on the routes and the holder staying, L1 gives one view, so it cures.
- **The residue, D-amb (not silent, not closed here).** A direct spelling is a name nobody wrote; P0 has no lookup record for its components. When the image holds a moving alias that denotes `S` beside the `M` view of the namespace it is named after (`h1`'s declarations), every `acme::a::…` is ambiguous, also for a name whose own walk never compared routes (`q1`: it died at a `need` first). A qualified namespace name that finds two different namespaces is always an error, so this cannot bind silently; the judge rejects the image. It is permanent test `rq_direct_spelling_meets_cross_side_alias_judged`, and the WP-245 retarget removes it. If the census ever shows judge rejections of this kind, the Kiln request is a lookup query for a spelled name; not asked now.

## 7. Changes to WP-253 fix round 3

Bug classes, for the brief: **(v) a view, liveness or side concluded from a resolved entity** (WA-E, `d5`–`d8`); **(vi) a see-through declaration trusted without its own written name** (`s1`, `s2`); **(vii) a redeclaration's lexical side read as the side lookup finds the entity on** (`h6`, `p3`, `p5`); **(viii) a proposal built on a step whose routes disagree** (`h1`). The implementer runs variant probes per class and lists them. Second reader and fix-up infrastructure are defect classes as always; nothing here asks Slip to decide what Kiln decides.

Pin: Slip's current pin is enough (`prev`, `lexical_ctx`, `shadow_using` are old API). Branch `wp/253-p0-per-name`.

1. **`rows.rs`, `enters`.** Delete it. Both call sites call `denotes`. `denotes_walk`: delete the `resolve_alias` test; refuse (`alias_dead`) when there are no target rows or the terminal row's found declarations are not all namespaces or aliases (`is_step`). §3.
2. **`rows.rs`, exposure.** `denotes_inner_namespace` becomes: the found declaration is a non-root namespace under the root (its own path), or is any namespace alias. No `using_target`, no `resolve_alias`. §2.2 row 2.
3. **`rows.rs`, `View`.** `Event::Enter(View)`; constructors `View::walked(Side)` (only `denotes`) and `View::outside_namespace()` (only the `Namespace` arm); the type lives in a private submodule. Hand-built tests build events through a `#[cfg(test)]` constructor.
4. **`rows.rs`, shadows.** In `route_events`, a found `UsingShadow`: `need`, then `carried` (§4), else `Event::Unseen(Cause::ShadowDead)`. Index using-declarators as `targets` does (terminal rows of role `UsingDecl` by `enclosing`; two for one declaration is "more than one"). Factor the walk-and-outcome part of `name()` so `carried` can ask a declarator's outcome and claim site; thread the file cache through `WalkCx`; memoise with an in-progress mark as `denotes` does.
5. **`world.rs`, θ.** `World::found_side(d) -> Option<Side>` (§5.2), memoised, with the chain rule as a pure function over three closures (`in_context`, `prev`, `π`) so it is unit-tested without a parse. `rows.rs` `need` and `anchor_found`, and `mod.rs` 340, read it for found entities; `need` of an alias, directive or shadow keeps π. The placement check runs on θ.
6. **`rows.rs`, the walk.** Run each route to a result and combine by §6's table; `Cause::StepDisagree`; delete `Death::Disagree`. An `Exposed` event makes its route `Unseen`, as today.
7. **Causes and counters.** `shadow_dead`, `step_disagree` join `Cause` and `m4.rq.unseen.<cause>` (11 causes, all always present).
8. **`spec/migrate.md`** as §8 below; **`docs/wp/WP-253.md`** "Fix round 3" with this note as the contract; **the ledger**: no new line (no Kiln workaround).
9. **Carried to WP-249:** A-applied (§4): a declined using-declarator claim refuses the names through its shadows. `step_disagree` and `shadow_dead` pin as 253r2 §2.6 (the units of every declaration on the recorded routes, the using-declaration's included, and the holder).
10. **Carried to WP-245:** the alias retarget that removes D-amb (§6) and `step_disagree` at `h1`.
11. **Not in this round:** the start side of a holder written outside its namespace (θ of the holder's entity; K2); θ for enumerators of a file-scope enumeration definition; `using enum`.

## 8. Spec changes

Exact text for `spec/migrate.md` at `927dd362c`. "Replace A with B" quotes enough of A to find it.

**RQ list (after RQ-22), add:**

> - **RQ-23** (design 253r3 §2) P0's outcome for a written name is a function of the events of its own components' routes and of facts obtained by walking the written names of the see-through declarations on them (a namespace alias, a written using-directive, a using-shadow). No view, liveness or side is concluded from a resolved entity (`resolve_alias`, a target's namespace, `strip_shadow`, `first`, `entity`). The view changes only at the start, at the root's own name, at a found namespace outside the root, and by `denotes`. `rq_inv_rows_reads_no_resolved_target` and `rq_inv_dead_written_name_never_keeps` hold it.
> - **RQ-24** (253r3 §4) A using-shadow on a route is trusted only when its using-declarator's own outcome keeps its entity: `keep`, or `reroot`/`spell` at a claim site (`carried`, §11.1). Otherwise the name is `unseen` (`shadow_dead`).
> - **RQ-25** (253r3 §5) The side of a found declaration is θ (§11.2): its π when it is written in an opening of its own namespace, else the θ of the declaration it redeclares. π of a declaration written outside its namespace is never read as the side lookup finds it on.
> - **RQ-26** (253r3 §6) A step whose alive routes leave different views is `unseen` (`step_disagree`); no proposal is built on it. The combination of a component's routes is the total table of §11.3.

**RQ-20:** replace "a using-directive or alias is trusted only when its own target name is alive as written (`denotes`, §11.1)" with "a using-directive or alias, **wherever its target lies**, is trusted only when its own target name is alive as written (`denotes`, §11.1)".

**§11.1, "Step":** after "Any other step is a declaration with a placement." add:

> A using-shadow is a see-through declaration too: it is a found declaration with a placement and a written name of its own, its using-declarator (`carried`, below).

**§11.1, "Exposed step":** replace "denotes a non-root namespace under the root (the namespace, or an alias whose resolved target is one)" with "is a non-root namespace under the root, or is a namespace alias (whatever it denotes: no rule reads its resolved target, RQ-23)". Replace the last sentence ("The root itself and namespaces outside the root have one view as written and are never exposed.") with "The root namespace and a namespace outside the root, found as themselves, have one view and are never exposed."

**§11.1, "`denotes(d)`":** replace "for a namespace alias or a written using-directive `d` whose target is under the root: the view" with "for every namespace alias and every written using-directive `d`, wherever its target lies: the view". Replace the code block's first line with:

```
no rows, a cycle, or T's terminal row found something that is not a namespace or alias   → unseen (alias_dead)
```

and its `Alive{cur}` line's comment with `→ cur      (Out, S or M)`. After "There is no "passes through the root" arm" paragraph add:

> There is no "outside the root" arm either (253r3 §3): a target that reaches a namespace outside the root through a root alias on the other side, through a using-directive in the root on the other side, or through an alias in an inline namespace of the root on the other side is dead as written, and its spelling finds another namespace in the image (`rq_udir_target_outside_root_dead_as_written_not_keep`, `rq_alias_target_outside_root_dead_as_written_not_keep`, `rq_udir_target_outside_root_staying_holder_moving_alias`). A target that names the outside namespace itself, or reaches it through an alias on the walk's own side or outside the root, denotes `Out`.

**§11.1, new term after "`denotes(d)`":**

> - **`carried(s)`** (design 253r3 §4) for a using-shadow `s` found on a route. `u` is the using-declaration that introduced `s` (Kiln `shadow_using`); `U` the name whose rows `u` holds with terminal role `using-decl`.
>
>   ```
>   no such name, or more than one                          → false
>   o := P0's outcome for U (§11.3; memoised; in progress or no holder → false)
>   o is keep                                               → true
>   o is reroot or spell_<s> V, and U has a claim site      → true
>   otherwise                                               → false
>   ```
>
>   An edit counts because it keeps the declarator's entity and leaves the shadow's place and π as they were; it assumes the edit is written (A-applied: K2 refuses the names through a shadow whose declarator's claim it declines). A `using enum` declaration's shadows have no such name and are not carried (superseded by WP-580). Block-scope and class-scope shadows are class L and are not asked.

**§11.2:** after "π is read from the plan's claims, never from the stay set (RQ-1)." add:

> **The found side θ** (RQ-25; design 253r3 §5). π is lexical; lookup finds a name in the views of its namespace where the entity is introduced. For a found declaration `d` that is not a namespace, an alias or a using-shadow:
>
> ```
> in_context(d):  L := the first lexical context of d that is not transparent (Kiln `is_transparent`);
>                 L is a namespace opening or the translation unit, and
>                 enclosing_namespace(L) == enclosing_namespace(d)
> in_context(d)                      → π(d)
> else p := Ast::prev(d):   some     → θ(p)
>                           none     → π(d)
> more than 1024 links               → none (unseen, placement)
> ```
>
> A declaration written in an opening of its own namespace has its π. One written elsewhere that redeclares (a qualified definition at file scope or in an enclosing opening, a friend that redeclares, a block-scope redeclaration) introduces nothing and takes the side of what it redeclares. One written elsewhere with no earlier declaration (a friend's or a block's first declaration, a tag first named in a class) declares its entity into the namespace enclosing its text: π. `need`, the direct spelling's side and the contest's found sides read θ; H, `found_refused`, the pins and every holder, alias, directive and shadow read π (`rq_found_side_chain_rule`, `rq_found_side_definition_at_file_scope`, `rq_found_side_friend_redeclaration_other_side`, `rq_found_side_block_scope_redeclaration`).

**§11.2 rule 3:** replace "(a qualified definition written outside every opening, `int legacy::f() {}` at file scope, is `Out`)" with "(a qualified definition written outside every opening, `int legacy::f() {}` at file scope, is `Out`; as a found declaration its side is θ, below)".

**§11.3, the walk's code block:** replace it whole with:

```
cur := Out if the leader follows `::`, else π(holder)
static check: any component with an Unseen event (its cause)               → Unseen
for each component c, leader through anchor:
    R := c's routes to read:  a step: every route;
                              an anchor: the selected routes, or every route when none is selected
    each route in R is run from the same cur and gives Alive(view), Dead or Unseen(cause):
        c is exposed and cur == M                                          → Unseen (its cause)
        for each step:
            Inline(n), the implicit directive of an unnamed namespace     → nothing
            Udir(d):  need(π(d))
                      t := denotes(d)                                      (unseen → Unseen)
                      if c's lookup is unqualified, π(d) == M and t == S   → Dead   (Shift, RQ-22)
                      cur := t
        f := the route's found declaration
        f is the root namespace:             cur := root_side;  used_root := true
        f is a namespace outside the root:   cur := Out
        f is any other namespace:            nothing
        f is a namespace alias:              need(π(f));  cur := denotes(f)            (unseen → Unseen)
        f is a using-shadow:                 need(π(f));  not carried(f) → Unseen (shadow_dead)
        otherwise (c is the anchor):         need(θ(f))                                (no θ → Unseen (placement))
    the component, by the first rule that matches (RQ-26):
        some route is Unseen                                   → Unseen (the first such route's cause, in Kiln's route order)
        c is a step and two alive routes left different views  → Unseen (step_disagree)
        some route is Dead                                     → Dead
        c is a step                                            → cur := the alive routes' one view
need(p):  alive iff p == Out or p == cur;  else Dead
```

**§11.3, bullets under the walk:**

- Replace the "Placement and view agree." bullet's first sentence with: "**Placement and view agree.** A found declaration whose θ (§11.2) is `Out` while the namespace holding it is under the root, or `S`/`M` while it is not, and an alias, directive or shadow whose π parts from its holding namespace the same way, makes its component `Unseen` (`placement`)". After the bullet's test name add: "; the parsed case is the enumerators of an enumeration defined at file scope, `rq_placement_enumerator_of_file_scope_enum_is_unseen`".
- Replace "A step's routes must agree; an anchor's are not compared" with "A step's alive routes must leave one view, else the name is `unseen` (`step_disagree`, RQ-26: the direct spelling would repeat the ambiguity when the second declaration is in the same inline namespace set, `rq_step_disagreement_inline_alias_twin_is_unseen`); an anchor's are not compared".
- In the list of hand-buildable events and tests, replace `rq_walk_two_routes_must_agree` with `rq_walk_step_combination_is_total` (both places it is named in §11.3).

**§11.3, the reader's code block (N-8):** replace the line

```
      a complete empty set → nothing found
```

with

```
      a complete empty set → read as NotInScope, below, over the declarations the row records
```

**§11.3, "The outcome":** after the table's last paragraph ("…then turns back into `keep`.") add:

> A direct spelling is a name nobody wrote: P0 has no lookup record for its components. When the image holds a moving alias that denotes `S` beside the `M` view of the namespace it is named after, the spelling is ambiguous there; a qualified namespace name that finds two namespaces is an error, never another binding, so the judge rejects the image (`rq_direct_spelling_meets_cross_side_alias_judged`). The fold's alias retarget (WP-245) removes it.

**§11.3, "Causes of `unseen`":** replace "`alias_dead` (a `denotes` target dead as written), `step_multi` (exposure (a)) and `step_paths` (exposure (b))" with "`alias_dead` (a `denotes` target dead as written), `shadow_dead` (a using-shadow whose declarator's outcome does not keep its entity), `step_multi` (exposure (a)), `step_paths` (exposure (b)) and `step_disagree` (a step's alive routes leave different views)". Replace "`placement` (π and view part)" with "`placement` (θ or π and the view part)".

**§11.3, the "Aliases" bullet:** append "; an alias or directive whose target reaches a namespace outside the root is read by the same walk, with no arm for the resolved target (253r3 §3)".

**Contests, kind 4:** replace "one entity (by its key) is found on two sides" with "one entity (by its key) is found on two sides (θ, §11.2: a header declaration in one observer and a file-scope definition of it in another are one side, `rq_contest_file_scope_definition_is_one_side`)".

**Counters table:** in the `m4.rq.unseen.<cause>` row replace the cause list with "`route_incomplete`, `route_missing`, `path_fail_closed`, `record_disagree`, `specifier`, `placement`, `alias_dead`, `shadow_dead`, `step_multi`, `step_paths`, `step_disagree`".

**Design 253r2** is not edited; `docs/design/notes/` gains this note, and 253r2's header gets one line: "Amended by 253r3: §2.2 lines `t := Out if…` and `cur := Out if its target…`, §2.4's last bullet and the `Disagree` death are replaced."

## 9. Tests (Decide 5)

All permanent, none `zz`. Parsed unless marked (h). Sources are in `253r3-cxx/` (mine) and `253r3-cxx/review/` (the re-check's), clang-checked; the stay sets are the reviewer's for their probes and the "DEP"/"stays"/"moves" comments for mine. Where the fold holds a fixture before P0 sees it (`p2`, `p3`, `p5`, `s1` are candidates), the test pins the hold as such and repeats the case on a hand-built world.

**The re-check's probes, each a named test:**

| Test | Probe | Expected |
|---|---|---|
| `rq_udir_target_outside_root_dead_as_written_not_keep` | e1; e4 as a second case | `v`: `unseen (alias_dead)`; the target `AL`: `none` |
| `rq_alias_target_outside_root_dead_as_written_not_keep` | e2 | `B::v`: `unseen (alias_dead)` |
| `rq_udir_target_outside_root_staying_holder_moving_alias` | e5 | `v`: `unseen (alias_dead)` |
| `rq_udir_target_outside_root_held_holder_keeps` | e3 | `v`: `keep` |
| `rq_found_side_definition_at_file_scope` | h6, h6b (`p1`) | `legacy::f`, `legacy::ev`: `reroot`; `f`, `ev` in the moving opening: `keep`; `m4.rq.unseen.placement` 0. (The reviewer's `…_is_unseen` name is not used: the answer changed.) |
| `rq_step_disagreement_inline_alias_twin_is_unseen` | h1 | `a::gm` in `h` and `legacy::a::gm` in `u`: `unseen (step_disagree)` |
| `rq_step_inline_alias_twin_in_staying_opening_direct` | h1b | the probe's outcomes today (the direct spelling; clang accepts the image) |

**The class (§2, §3):**

| Test | Proof | Expected |
|---|---|---|
| `rq_inv_rows_reads_no_resolved_target` (h) | — | the counts of §2.3 |
| `rq_inv_dead_written_name_never_keeps` | the matrix of §2.3 | no `keep`, no `reroot` in a dead cell; `keep` in each control |
| `rq_udir_target_through_root_directive_other_side_not_keep` | `d5` | `v`: `unseen (alias_dead)` |
| `rq_udir_target_through_inline_namespace_alias_not_keep` | `d6` | `v`: `unseen (alias_dead)` |
| `rq_block_udir_target_dead_as_written_not_keep` | `d8` | `v`: `unseen (alias_dead)` |
| `rq_denotes_outside_target_alive_keeps` | `d1`, `d2`, `d7` | `v`, `Q::v`: `keep` |
| `rq_denotes_table` (h) | — | every row of §3's table, as events and the `denotes` result |
| `rq_step_two_aliases_outside_root_one_dead` | `q2` | `B::v`: `unseen (alias_dead)` (the route through `P::B`) |
| `rq_step_exposure_any_alias` (h) | — | an alias found on an exposed step is `Exposed` whatever its target; a root or outside namespace found as itself is not |

**Shadows (§4):**

| Test | Proof | Expected |
|---|---|---|
| `rq_shadow_split_declarator_not_keep` | `s1` | `a::f` in the using-declaration: `split`; `f(1)`: `unseen (shadow_dead)` |
| `rq_shadow_declarator_spelled_keeps` | `s2` | `AL::v`: `spell_out x`; `v`: `keep` |
| `rq_shadow_rerooted_declarator_keeps` | `s3` | `legacy::a::T`, `legacy::a::f`: `reroot`; `T`, `f`: `keep`; `m4.rq.unseen.shadow_dead` 0 |
| `rq_shadow_uneditable_declarator_is_unseen` | `s3` with the using-declaration written by a macro | `T`: `unseen (shadow_dead)` |
| `rq_carried_rule` (h) | — | every outcome × with and without a claim site; no name; two names; in progress |

**θ (§5):**

| Test | Proof | Expected |
|---|---|---|
| `rq_found_side_chain_rule` (h) | — | in context; one and two `prev` links; no `prev`; the bound |
| `rq_found_side_readonly_declared_defined_at_file_scope` | `p2` | `legacy::f`: `keep`; the mover's `f`: `spell_s legacy` (or the WP-234 hold, pinned as such) |
| `rq_found_side_friend_redeclaration_other_side` | `p3` | `f()` after the friend: `spell_s legacy`, never `keep` |
| `rq_found_side_definition_in_enclosing_opening` | `p4` | `a::f`: `keep` |
| `rq_found_side_block_scope_redeclaration` | `p5` | `f()`: `spell_s legacy` |
| `rq_found_side_template_and_class_at_file_scope` | `p7` | `legacy::C`, `legacy::tf`: `reroot` |
| `rq_placement_enumerator_of_file_scope_enum_is_unseen` | `p6` | `legacy::A`: `unseen (placement)` (MF-P1's permanent parsed case) |
| `rq_contest_file_scope_definition_is_one_side` | a shared header's `legacy::f()` seen after the header declaration in one unit and after `int legacy::f() {}` in another | `contested` 0 |

**Step combination (§6):**

| Test | Proof | Expected |
|---|---|---|
| `rq_walk_step_combination_is_total` (h; replaces `rq_walk_two_routes_must_agree`) | — | every list of one to three results over `Alive(S)`, `Alive(M)`, `Alive(Out)`, `Dead`, `Unseen`, as a step and as an anchor: the row of §6's table |
| `rq_direct_spelling_meets_cross_side_alias_judged` | `q1` | `a::gm` in `k`: `spell_m legacy::a`; the comment names D-amb and `q1_post_direct` |

**FR2 tests whose expectation changes:** `rq_step_two_declarations_not_keep` (`t2`) and `rq_walk_route_agreement_two_aliases` (`ag`): `unseen (step_disagree)`; `rq_denotes_dead_target_positions`, the chain case, if it reached `spell_m` by disagreement: the same; `rq_placement_view_mismatch_is_unseen` (h) reads θ. The implementer lists every other flip with its rule.

**Mutants that must die:**

| Mutant | Killed by |
|---|---|
| E1 the "outside the root → `Out`" arm restored at a directive step | `rq_udir_target_outside_root_dead_as_written_not_keep`, `…_staying_holder_moving_alias`, `rq_inv_rows_reads_no_resolved_target` |
| E2 the same at a found alias | `rq_alias_target_outside_root_dead_as_written_not_keep` |
| E3 `denotes` of an outside target returns π(d) instead of `Out` | `rq_denotes_outside_target_alive_keeps`, `rq_denotes_table` |
| C1 `carried` always true | `rq_shadow_split_declarator_not_keep`, `rq_shadow_uneditable_declarator_is_unseen` |
| C2 `carried` true only for `keep` | `rq_shadow_rerooted_declarator_keeps`, `rq_shadow_declarator_spelled_keeps` |
| T1 θ := π | `rq_found_side_definition_at_file_scope`, `rq_found_side_friend_redeclaration_other_side`, `rq_found_side_block_scope_redeclaration` |
| T2 θ follows `prev` also for an in-context declaration | `rq_found_side_chain_rule` |
| T3 in-context tested by `ctx == lexical_ctx` | `rq_found_side_chain_rule`; any parsed fixture with a redeclaration in a reopened namespace |
| P1 the placement check dropped | `rq_placement_enumerator_of_file_scope_enum_is_unseen` |
| X2 disagreement is `Dead` again | `rq_step_disagreement_inline_alias_twin_is_unseen`, `rq_walk_step_combination_is_total` |
| X3 rule 3 before rule 2 | `rq_walk_step_combination_is_total` |
| X4 an alias of an outside namespace not exposed | `rq_step_exposure_any_alias` |
| FR2's M1–M14, N1, R2, R4 | their FR2 tests |

## 10. Kiln requests (Decide 6)

Checked on Kiln `origin/main` `5fcad9014`: every record this design reads exists. No new record. Two confirmations, to kiln-helper now, with the sources pasted (it cannot read Slip's repository). Neither blocks the round; a "no" to any point is a Kiln defect with the source as its reproduction, and Slip's own parsed tests would fail on it first.

- **K-k (confirm, with conformance tests): redeclarations not written in their own namespace.** Slip now reads `Ast::prev`, `DeclArena::lexical_ctx` and `Ast::enclosing_namespace` to find where a found declaration's entity was introduced. Please pin, in `spec/ast.md` §4 and tests:
  1. For a namespace member's qualified redeclaration or definition written at file scope or in an enclosing namespace's opening (a function, a variable, a class, an opaque enumeration, and the templates of each; `p1`, `p4`, `p7`): `lexical_ctx(d)` is the context it is written in; `prev(d)` is the declaration it redeclares, never `None`; `enclosing_namespace(d)` is the entity's namespace.
  2. For a friend function or class declaration that redeclares an entity already declared in its namespace (`p3`): `lexical_ctx` is the class; `prev` is that earlier declaration. For a friend's first declaration: `prev` is `None`.
  3. For a block-scope function or `extern` variable declaration (`p5`): `lexical_ctx` is not a namespace opening; `prev` is the visible namespace-scope declaration when there is one, else `None`.
  4. For a redeclaration in a reopened namespace: `enclosing_namespace(lexical_ctx(d)) == enclosing_namespace(d)` (the primary context on both sides).
  5. Which declaration `Route::found` and the row's `found` give for a name looked up after each of 1–3. Slip is right either way; the answer goes in §18.16.4 next to "the visible redeclaration".
- **K-l (confirm): a using-declaration's rows.** The using-declarator's rows are held by the `Using` declaration that `shadow_using(s)` returns for each of its shadows, with terminal role `using-decl`; `using a::f, b::g;` makes one `Using` declaration per declarator; and what holds the rows of `using enum E;`'s name and with which role (Slip fails closed there today; if Kiln can give them role `using-decl` held by the `UsingEnum`, enumerators through it are walked with no Slip change).
- **Not asked.** "The declaring opening of a found declaration" (the re-check's suggestion): `prev` and `lexical_ctx` already say it. A lookup query for a name Slip would spell (D-amb, §6): the judge covers it; ask only if the census shows rejections. All paths for a qualified step (K-h): as 253r2.

## 11. For the operator

1. The wrong answer came from one shortcut: when a `using namespace` or a namespace alias pointed outside the old root, Slip trusted where it pointed and did not check the name it was written with. That name can itself stop meaning the same thing after the move. The shortcut is removed; Slip now always checks the written name.
2. Looking for every place of the same kind, I found two more, each confirmed with clang as a silent change of meaning: names reached through a `using X::f;` declaration that Slip cannot fix up, and names found through a friend or block-scope redeclaration written on the other side of the move. Both are closed in this design, with tests.
3. The rule is now one sentence that a reviewer can check mechanically, and a test that fails if the code reads "what a name resolved to" where it must read "the name as written".
4. Functions defined as `int llvm::f() { … }` at file scope (about 2,000 in LLVM's `lib/`) no longer cause refusals. No Kiln change is needed for that; Kiln already records what Slip needs. Two small confirmations go to the Kiln agent.
5. When two ways of reaching a namespace stop agreeing after the move, Slip now refuses instead of proposing a spelling that might not compile. One rare leftover of that kind can still produce an image that does not compile; it cannot produce one that compiles and means something else, and the check of the result rejects it.

## 12. Not verified

- **Kiln's answers.** Nothing was run against Kiln. That `prev` links a file-scope definition, a redeclaring friend and a block-scope redeclaration to what they redeclare; that a friend's and a block declaration's `lexical_ctx` is the class and the block's function; that a using-declarator's rows are held by the `Using` declaration: from Kiln's spec and API comments. K-k and K-l ask; the parsed tests of §9 fail if any is false.
- **Whether `p2`, `p3`, `p5`, `s1` reach P0** past the fold's holds. If one is held, its test pins the hold and the hand-built case carries the rule.
- **The volume numbers** are a regular expression over source text (`253r3-cxx/np1.py`), not a parse: a lower bound for uses, and an order of magnitude for the share.
- **`shadow_dead`, `step_disagree` and the widened `step_paths` at 0 on LLVM** are expectations; the census measures them.
- **A-applied** is an obligation on WP-249 that nothing enforces yet.
- **Lemma V** is an argument, with `d1`–`d8` and 253r2's proofs as its instances; I did not enumerate every way a view under `--to` can fail to exist.
