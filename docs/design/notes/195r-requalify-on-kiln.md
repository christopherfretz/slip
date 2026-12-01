# Design revisit: WP-195, the requalification rule engine (after fix round 4, re-check e)

Fable design revisit, 2026-12-01. Read-only; no cargo. Read: the brief, re-check e and the b–d findings, the FR4 handback, `origin/wp/195-fr4` (`docs/wp/WP-195.md`, `requalify/rules.rs` and `context.rs` in the parts cited, `slip_reduce/src/fold.rs` 1225–1345, `relocate/members.rs` head), design 09 §5–§7 and §11.3, the F1-ADL note, the ledger, the 193k3 design, and the 2026-11-30 sweep and revisit. Eight repros were compiled with clang 19 (`.build/design-195r/repro/`). WP-3848's text is in neither repository; I worked from the brief's description.

## §0 Decisions

1. **Two root causes, not nine.**
   - **A, a wrong planner model:** the engine reasons from the *intended side of an entity* (the stay set) while the image is made by the *placement of each declaration's text* (block dispositions). Where the two differ, every rule is wrong. FR4 patched that per row. It is one fold invariant (§2). This is P2-1, P2-2, P1-a, carried s6, and mutants E1 and E3.
   - **B, emulated lookup:** every remaining P1 and P3 is Slip predicting what post-image lookup finds. That becomes one Kiln door, `postworld`, with two questions (§3). This is P1-b, P1-c, P1-d, P1-e, P3-1 and the carried f1c, N-C1 and e1d classes.
2. **The view Kiln gets is the edit plan, not the intent:** a placement per declaration, read from the block decisions. Then a stay the image does not honour can never be believed again, by construction.
3. **One API with a valve.** `relookup(row, view)` and `lookup_as(row, spelling, view)` answer `Same | Changed(delta) | NotRecomputed(why)`. Kiln grows coverage behind it (3848, then 3887, then 3696); Slip is written once and refuses on `NotRecomputed`.
4. **Pins are Kiln-checked too:** a pin set is emitted only if `relookup` under the view with those units staying answers `Same`; otherwise `pin none`. P2 stops being a review class.
5. **P2-1 ruling:** an unread skipped group never decides a disposition. A block whose parsed members all stay is `AllStayers` and is not renamed. Design 09 §5.1 M2 and §5.2's last bullet are amended (§2.2).
6. **Interim: 195 FR4 merges now**, on the reviewer's two conditions (§5). No fix round 5 on the emulators, ever. The next package is the fold change (S2), which removes the round's whole LLVM cost.
7. **Operators, literal operators, implicit and dependent calls leave the rule engine's judgement.** Retention is the fold's holds (F1-ADL); the engine only asks Kiln's `relookup` afterwards.

## §1 Diagnosis (Q1)

| Finding | Root cause | Mechanism at fault | Closed by |
|---|---|---|---|
| P2-1 (n-e13, n-e14) | A: wrong model | `fold.rs:1306` makes an all-stayer block `Mixed` for a skipped group; `plan_blocks` renames every `Mixed` block; the row guard has no pin for it | S2 (D-skip) |
| P2-2 (n-e8) | A: a second population | `block_mover_pins_of_opening` re-derives a block's members from `lexical_ctx` and misses linkage blocks; the members fact already has them | S2 (pins from the members fact) |
| P1-a (w-e1, w-e4, n-e9, n-e10), carried s6, w-e5 | A: honesty checked per row, on `d` and `first(d)` | `stay_in_moving_block`, `stay_not_honoured`: a declaration no row names, or a stayer's other declaration, is never checked | S2 (H, per member declaration, at the fold) |
| P1-b (d-e1, d-e15) | B: a keep whose premise is "the emulator had no answer" | `resolve_qualifier_post` → `None`; `relative_target_dangles` returns false | S2b (refusal), then S5 |
| P1-c (d-e12, d-e13) | B, plus a positional model missing | `namespace_openings_fate`, `post_namespace_exists`: existence per translation unit, not per point | S5 on KQ-A (V4) |
| P1-d (e1f) | B: a guard missing on one of two paths through an emulator | `verdict_dependent` does not take the P1-1 exclusion; candidate sets are emulated (`dependent_comparison`, `operator_gain_consulted`) | S2b (refusal), then S6 on KQ-B |
| P1-e (e1h, e1i), e1j, m3c | B: no model of the ordinary stop scope (un-hiding) | `ordinary_unqualified_keeps`, `moved_ctx_lookup_gains`; for identifiers `check_first_identifier` | F1-ADL H3 (WP-3886), S6; identifiers S7 on KQ-C |
| carried e1d, f1c | a Kiln record missing | no row for a builtin-selected operator | WP-3849 at the pin, then S6 |
| P3-1 (e1k, mt-e2d) | B: a coarse fail-closed emulator | `operator_gain_consulted`: `asks` always true with no associated set | S6 |
| I (d-e7, d-e8) | not the engine: verify compares an alias or directive target without the rule's mapping across headers | `slip_verify` | the queued verify-U package; both land there as tests |

**Emulation that a Kiln query replaces** (by name and doc comment; bodies read for the ones in the table above):

- *Names, qualifiers, namespace targets (→ KQ-A, S5).* `rules.rs`: `qual_matches_post_image`, `resolve_qualifier_post`, `qualifier_names_other_namespace`, `qualifier_touches_from`, `using_decl_split_or_merge`, `using_shadow_keeps`, `merged_names_hazard`, `post_namespace_exists`, `relative_target_dangles`, `directive_reaches_entity`, `directive_scope_applies`, `directive_post_targets`, `alias_reachable_from_ctx`, `resolve_alias_post_target`, `parent_namespace_visible`, `apply_rule_to_visible`. `context.rs`: `namespace_path_exists`, `namespace_openings`, `namespace_openings_fate`, `NsNameIndex` with `ns_names_index`, `names_declared_in`, `namespace_declares`, `namespace_declares_any`, `untouched_decl_target_reliable`, `collect_decl_target_refs`, `compute_decl_target_reliable`, `decl_post_ns`, `parent_namespace_post_path`, `udir_applies_post`, `alias_visible_post`, `moved_target_holders`, `collect_moved_holders`, `directive_of_row`, `written_inline_ns`, `visible_names`, `canonical_visible_names` and `segs_start_with` as lookup keys.
- *Calls, operators, dependent sets (→ KQ-B, S6).* `adl_reach`, `adl_reach_of_row`, `verdict_adl_only`, `unknown_set_verdict`, `comparison_operator`, `operator_gain_consulted`, `member_only_operator`, `dependent_comparison`, `moved_ctx_lookup_gains`, `to_namespaces_declare`, `is_local_decl`.
- *Unqualified names and capture (→ KQ-C, S7).* `ordinary_unqualified_keeps`, `r2b_keeps`, `check_first_identifier`, `unknown_capture_verdict`, `captured_target_verdict`, `CaptureSource::{capture_status, root_shadowed}`.
- *Wrong model, replaced by the fold (S2), not by Kiln.* `stay_in_moving_block`, `stay_not_honoured`, `unit_holder`, `lexical_namespace`, `unit_decl`, `block_mover_pins`, `block_mover_pins_of_opening`, `alias_pins`; then with S5 `block_moves`, `root_opening` and `dangling_target`'s pin search.

**What stays Slip's:** ownership (R1), tiers (R8, R12, `tiers.rs`), the candidate order of spellings (R3, R4, R10), the U1/U3 target decisions of the fold, votes, the claim writer, and which units a refusal offers as pins.

## §2 Placement: the fold invariant (Q3)

### 2.1 Model

- `σ(u)`: the side the basis wants for unit `u` (S stays, M moves).
- `π(B, m)`: where the image puts member text `m` of opening `B`: M if `B`'s root opening is renamed and `m` is not inside a wrap run, else S.

**H (placement honesty).** For every opening `B` under the rule root in every owned file, and every row `m` of its members fact (all observers, all readings, nested openings and linkage or `export` blocks included): `π(B, m) = σ(m.key)`.

- H is checked **once, at the fold**, over the members fact. That fact is keyed by `namespace_scope_unit` for every member declaration, so a redeclaration, a definition, an out-of-line member definition and a friend-first function are all rows of their unit.
- A block that violates H refuses at its root opening: reason `stay_not_honoured`, pin set = the root's subtree movers (`subtree_movers`, already computed). Staying them makes the block `AllStayers`.
- `FoldOptions.wraps: Unwired | Wired`. `Unwired` (today): every `Mixed` block with a stayer violates H. `Wired` (WP-194): a stayer violates H only if no wrap run covers it; 194's own reasons apply first.
- The requalifier then never asks whether a stay is honoured. The row guard and ledger row 96 are deleted.

### 2.2 D-skip (P2-1)

Dispositions are computed from parsed members only:

| Parsed stayers | Parsed movers | Disposition |
|---|---|---|
| 0 | any | `AllMovers` (unchanged) |
| > 0 | 0 | `AllStayers`, **skipped group or not** |
| > 0 | > 0 | `Mixed` |

- An unread skipped group goes where the bytes around it go, and is reported as `uncovered` with the block's disposition. Nothing else reads `has_unread_skipped_group` for a disposition.
- **Why this is right, not only cheaper.** (1) Nothing in an `AllStayers` block changes, so no observer of the plan can be broken (193k3 §3.2 checks only blocks with another disposition; KN2's partition says exactly which bytes no reading lexed). (2) The group is residue either way (09 §9.4). (3) The usual shape is `#if A` / definition / `#else` / the other definition of the same entity (MathExtras.h:696). The old rule moves the unread alternative of a stayer to the new root, which is wrong whenever that configuration is built; the new rule keeps the alternatives together.
- 09 is amended: §5.1 M2 drops "and `B` has no uncovered range at member level"; §5.2's last bullet becomes the first bullet above. §5.3's "a refusal pins something" paragraph already says a root with no mover is kept whole.
- The reviewer's two options compared: "not renamed" is this rule. "A block-level refusal with its own reason" is rejected for a block with no mover: it has no pin, so it is P2 by definition.

### 2.3 P2-2

Pins for any block-level refusal come from the members fact (the fold's `subtree_movers`), which records linkage-block members (SF-G1). `block_mover_pins_of_opening` and its `lexical_ctx` walk are deleted with the guard.

## §3 The target design (Q2)

### 3.1 The view

Built once per translation unit by `slip_kiln::postworld` from the basis. Slip passes ids and sides, never names except the rule's.

```
NsView {
  from:      DeclId                 the root namespace (primary context)
  to:        [Symbol]               the rule's destination path; components absent from the unit are created
  placed:    DeclId -> S | M        every namespace-definition and every namespace-scope declaration
                                    (through linkage and export blocks) lexically under `from`;
                                    encoded as a default per opening plus exceptions (wrap runs)
  retarget:  DeclId -> S | M        per using-directive and namespace alias whose target is under `from`:
                                    the view the fold's U1/U3 decision gives it (default S)
}
view.overlay(stays: [DeclId]) -> NsView      the same view with those declarations' units placed S
```

`placed` is `π` of §2.1 for this unit's declarations. It is derived from block decisions and wrap runs, not from the stay set.

### 3.2 The two questions

```
relookup(row, view)            -> Answer     the row as written
lookup_as(row, spelling, view) -> Answer     the row with another qualifier
Answer   := Same | Changed(Delta) | NotRecomputed(Why)
Delta    := step, lost: [DeclId], gained: [DeclId], selected: Option<DeclId>   (bounded lists plus counts)
Spelling := { global: bool, ns: (DeclId, S | M), drop: u8, tail_from: u8 }
```

- `row`: a written-reference entry of any role (names, qualifier components, using-declarators, using-directive and alias targets, `Operator`, `UdSuffix`, `Implicit`), a per-specialisation row, or a definition-context found set.
- `Spelling`: the namespace path of view-namespace `ns` from the root with `drop` leading components omitted, then the written qualifier's components from index `tail_from` (classes, as written), then the row's own name. Kiln derives each component's identifier; unnamed components are skipped, inline ones written only where the row wrote them.

**Invariants Slip relies on (the contract):**

| | Invariant |
|---|---|
| V1 total | Every row gets an answer. What Kiln cannot replay is `NotRecomputed(why)`, never `Same`. |
| V2 recomputed | `Same` only after re-running each lookup step the row recorded under the view, or by a theorem Kiln states in its spec: no table a step read is changed by the view; equal found sets per looked-up name with the same arguments; for a non-dependent call, winner ∈ post set ⊆ pre set. Dependent sets need equality. |
| V3 identity | An empty view answers `Same` for every row. Kiln gates this on whole corpora. |
| V4 positional | The view never reorders. A declaration is visible to a row iff it precedes the row. A view of a namespace exists at a point iff a declaration placed in it (a namespace-definition counts) or a resident's declaration precedes that point. |
| V5 split | `from::P` becomes two views: S at `from::P` with the S-placed members, M at `to::P` with the M-placed members and the residents already there. Inline flags carry over; a resident of that name with another inline flag is `NotRecomputed(InlineMismatch)`. |
| V6 retarget | A directive or alias with a `retarget` entry is taken to denote that view by every other row. Its own target row is judged against the entry: `Same` iff its text finds exactly that view at its position. |
| V7 unplaced | A declaration under `from` with no placement makes every row that reads its namespace `NotRecomputed(Unplaced)`. |
| V8 sets | A using-declarator is `Same` iff it names the same set of declarations. A namespace-terminal row outside `from` is `Same` iff it finds the same namespace. |
| V9 proof | For the image made by exactly these placements and checked spellings, Kiln's parse of the post-image records the same entity at the row. Slip's row oracle (S8) counts violations; the count must be 0. |
| V10 cost | Building a view is linear in the declarations under `from` and `to`. A row none of whose looked-up names is declared under `from` or in `to`'s closure, and with no associated namespace there, is answered in O(1). `overlay` costs O(stays). |

**Which Kiln work answers which rows** (`NotRecomputed` until then):

| Rows | Kiln |
|---|---|
| qualified names, qualifier components, using-declarators, directive and alias targets; `lookup_as` with `global: true` | KQ-A (extends WP-3848) |
| unqualified calls, operators, literal operators, implicit lookups, per-specialisation rows, dependent sets | KQ-B (extends WP-3887 = KR23), on WP-3849's rows and WP-3885/3886's routes |
| unqualified non-call names, the first component of any spelling without `::`, block-scope directives | KQ-C (new; on WP-3696's record) |

### 3.3 The engine: one closed table

After R1 (ownership) and the tier of the row's tokens, every row lands in exactly one arm.

| Arm | Premise | Result |
|---|---|---|
| E0 | `relookup(row) = Same` | keep (a keep vote) |
| E1 | `Changed`; the row is respellable (a named, non-operator name at an editable tier in owned text); the first candidate `c` in policy order with `lookup_as(row, c) = Same` | edit to `c` |
| E2 | `Changed`; not respellable, or no candidate is `Same` | refuse with the class's 09 reason (`not_owned`, `macro_body`, `crossing`, `dependent`, `adl_hold`, `dangling_target`), pins by §3.4 |
| E3 | any `NotRecomputed(why)` | refuse, cause `kiln/not-recomputed:<why>`, pins by §3.4 |

- **Candidate order (policy; R3, R4, R10).** (1) the written form with the fewest changed components (same `drop`); (2) the full path without `::`; (3) the full path with `::`. `ns` is the view the row's pre-image entity is placed in. Until KQ-C is at the pin only (3) can be `Same`; that costs a `::`, not correctness.
- **Directive and alias targets (M4-R4).** The `retarget` entry is the fold's decision. E0 if the text already finds that view. E1 writes `::to::P` or `from::P`. Positional existence (d-e12, d-e13) and a removed alias on the path (d-e1, d-e15) are `Changed` by V4 and V6; no Slip rule knows about them.
- **Using-declarations (U2).** The declarator row is E0 or E1 by V8. A split set is `Changed` under every single spelling, so it reaches E2 unless the U2 two-declaration edit is planned; that edit's two declarators are each checked by `lookup_as`.
- **Dependent names (R9).** `relookup` on the definition set and on every recorded specialisation row. E1 only if `lookup_as` is `Same` for the definition set and keeps every recorded winner. Otherwise `refuse(dependent)`.
- **Operators, literal operators, implicit lookups, ADL-only calls.** Never E1. Retention is planned before the round by the fold's holds, and arrivals are fenced by G-res and H3 (F1-ADL §3, §4). The engine asks `relookup` (KQ-B): `Same` keeps; this is also the precision step F1-ADL §4 assigns to KR23. No operator-specific code remains in `rules.rs`.
- **Read-only rows.** E0, or `refuse(not_owned)`.
- **Observers.** Each observer's answer is its own; reduce's unanimity (`contested`) is unchanged.

### 3.4 Pins

`P0` = the movers among: the row's holder unit, the units of `Delta.lost` and `Delta.gained`, and for call rows the bringers and `found` units of WP-3885's routes. Then:

- if `relookup(row, view.overlay(P0)) = Same` (or `lookup_as` for a row with a candidate): emit `P0`, minimised by dropping units one at a time while the answer stays `Same` (at most 8 probes);
- otherwise `pin none`, and the report names the delta.

A pin set is therefore a cure by Kiln's word. H (§2) makes the stays real in the next round.

### 3.5 Two checks that keep it honest

- **Kiln:** V3 on corpora.
- **Slip (S8, the row oracle):** parse the applied post-image; every row answered `Same` or edited by E1 must name the pre-image entity under the view. A difference is a Kiln defect with its repro attached. Required 0 on the suite and on `lib/Support`.

## §4 Kiln requests

Sent to kiln-helper at once. All three are **design** at Kiln (its Fable), implementation after. WP-3885, WP-3886 and WP-3849 are consumed unchanged.

### KQ-A, extends WP-3848: the view, and relookup of names

> **Counterfactual namespace lookup: the contract Slip needs from WP-3848's fix.** Slip moves namespace `from` to `to` declaration by declaration and must not predict lookup itself. It needs one view type and two questions.
>
> **View:** `from` (namespace), `to` (a path whose components may not exist in the unit), `placed: DeclId -> S|M` for every namespace-definition and namespace-scope declaration lexically under `from`, and `retarget: DeclId -> S|M` for using-directives and namespace aliases whose target is under `from`. `overlay(stays)` gives the same view with more declarations placed S.
>
> **Questions:** `relookup(row, view)` and `lookup_as(row, spelling, view)`, each `Same | Changed{step, lost, gained} | NotRecomputed(why)`. `spelling` is `{global, ns: (namespace, S|M), drop, tail_from}`; you derive the identifiers.
>
> **Invariants we rely on:** V1–V10 of the table sent with this request (total; never `Same` without recomputing or a stated theorem; the empty view is `Same` everywhere; positional; the split with residents; retargets; unplaced declarations; using-declarator sets; agreement with your own parse of the post-image; cost).
>
> **This stage:** rows found by qualified lookup, qualifier components, using-declarators, using-directive and alias targets, and `lookup_as` with `global: true`. Everything else answers `NotRecomputed(NeedsCallReplay | NeedsScopeReplay)`.
>
> The two silent paths you found on 11-30 are V2 and V6. Repros (clang 19 accepts each; expected answers beside them):
>
> ```cpp
> // A1: positional existence
> namespace legacy { namespace x { constexpr int y = 1; } }   // O1
> namespace A = legacy::x;                                     // r1
> namespace legacy { namespace x { constexpr int z = 2; } }   // O2
> static_assert(A::y == 1);                                    // r2
> ```
> View `O1 → M, O2 → S`, `retarget(A) = M`: `relookup(r1)` = `Changed{lost: legacy}` (no S declaration of `legacy` precedes r1; clang on the naive image: "undeclared identifier 'legacy'"). `lookup_as(r1, {global, (x, M)})` = `Same`. `relookup(r2)` = `Same`. View `O1 → S, O2 → M`, `retarget(A) = S`: all `Same`.
>
> ```cpp
> // A2: a removed name that names another namespace
> namespace other { namespace sub { constexpr int v = 1; } }
> namespace legacy { namespace sub = other::sub; constexpr int m = 0; }   // block → M
> using namespace legacy::sub;                                            // r1
> static_assert(v == 1);
> ```
> `relookup(r1)` = `Changed{lost: the alias}`, not `Same`.
>
> ```cpp
> // A3: an arriving namespace named like a component of a written directive
> namespace sub { constexpr int v = 1; }
> namespace legacy { namespace sub { constexpr int v = 2; } }                       // → M
> namespace acme { namespace user { using namespace sub; constexpr int r = v; } }   // resident; r1 = `sub`
> static_assert(acme::user::r == 1);
> ```
> `relookup(r1)` = `Changed{gained: legacy::sub as acme::sub}` (naive image: the assert fails), or `NotRecomputed(NeedsScopeReplay)` until KQ-C. Never `Same`.
>
> ```cpp
> // A4: a using-declarator's set splits
> namespace legacy { constexpr int f(int) { return 1; } }    // S
> namespace legacy { constexpr int f(long) { return 2; } }   // M
> namespace user { using legacy::f; constexpr int r = f(1L); }
> static_assert(user::r == 2);
> ```
> `relookup(using-declarator)` = `Changed{lost: f(long)}`.
>
> ```cpp
> // A5: the destination is absent from the unit (the 11-30 ask)
> namespace legacy { int f(); namespace a { int g(); } }
> int h() { return legacy::a::g(); }
> ```
> All M, `to = acme`: `relookup(legacy::a::g)` = `Changed{lost: legacy}`; `lookup_as({global, (a, M)})` = `Same`.

### KQ-B, extends WP-3887 (KR23): call rows under the same view

> **Counterfactual call resolution takes KQ-A's view and answer type.** Rows: unqualified calls, operators (rewritten and reversed candidates included), literal operators, the implicit rows of WP-3886, per-specialisation rows, definition-context found sets. `Same` by equal sets per looked-up name, or by winner ∈ post ⊆ pre for a non-dependent call, or by re-running overload resolution; `Changed{selected}` otherwise. `lookup_as` on a call row judges the qualified form (no ADL). A row WP-3849 does not yet record (a builtin-selected operator with a class or enumeration operand) must exist, or its expression's holder answers `NotRecomputed`.
>
> ```cpp
> // B1: a resident template wins in a dependent row (Slip probe e1f)
> namespace acme { template <class T> constexpr int operator+(T&, T&) { return 2; } }
> namespace legacy {
> struct P { constexpr int operator+(const P&) const { return 1; } };
> template <class T> constexpr int k() { T a{}, b{}; return a + b; }
> }
> static_assert(legacy::k<legacy::P>() == 1);
> ```
> All M: the row of `+` in `k<P>` = `Changed{selected: acme::operator+<P>}`.
>
> ```cpp
> // B2: a hider stays (Slip probe e1h)
> namespace other { struct Q {}; constexpr int operator+(Q, long) { return 1; } }
> constexpr int operator+(other::Q, int) { return 2; }
> namespace legacy { constexpr int operator+(other::Q, const char*) { return 0; } }   // S
> namespace legacy { constexpr int k() { return other::Q{} + 1; } }                   // M
> static_assert(legacy::k() == 1);
> ```
> `relookup(+)` = `Changed{gained: ::operator+(Q, int), selected: it}`. With `overlay({k})`: `Same`.

### KQ-C, new (on WP-3696's record): unqualified replay under the view

> **Unqualified lookup at a written position, under KQ-A's view.** WP-3696's frozen scope and watermark, with namespace-level reads going through the view, for: unqualified non-call names; the first component of any qualified name or `lookup_as` spelling without `::`; block-scope using-directives. Same answer type and invariants. This removes Slip's byte-keyed capture test.
>
> ```cpp
> // C1: a candidate qualifier captured by a class scope
> namespace legacy { struct T { static constexpr int v = 1; }; }             // M
> namespace legacy { struct U { struct acme { struct T { static constexpr int v = 9; }; };
>   static constexpr int g() { return T::v; } }; }                            // S
> static_assert(legacy::U::g() == 1);
> ```
> `relookup(T)` = `Changed{lost: T}`. `lookup_as({global: false, (legacy, M)})` = `Changed{gained: U::acme}` (naive image: the assert fails). `lookup_as({global: true, ...})` = `Same`.
>
> ```cpp
> // C2: capture through a resident's directive (Slip N-C1)
> namespace other { constexpr int h(int) { return 2; } }
> namespace acme { using namespace other; }                 // resident
> constexpr int h(long) { return 1; }
> namespace legacy { constexpr int k() { return h(1); } }   // M
> static_assert(legacy::k() == 1);
> ```
> `relookup(h)` = `Changed{gained: other::h, selected: it}`. `lookup_as({global: true, ns: the global namespace})` = `Same`.

Ledger rows 61 (directive to row link) and 62 (scope per found-set member) need no separate Kiln work once S5 and S6 land: Kiln uses both internally.

## §5 The interim (Q4)

**Merge `wp/195-fr4` now.** It only adds refusals to FR3, verify rejects every wrong image found, and 194 and 196 stack on it. Conditions (S1, coordinator-sized, tests and text only):

1. Every finding lands as a carried non-`zz` test pinning today's output **and** verify's rejection: w-e1, w-e4, n-e9, n-e10 (verify: mismatch or indeterminate; it links, not compiles), d-e1, d-e15, d-e12, d-e13, e1f, e1h, e1i, e1d, e1j, m3c, w-e5; n-e13, n-e14 (`pin none`), n-e8 (`pin none` today); e1k and mt-e2d (over-refusal); n-e15 (kills E3). The f1c and s6 carried tests gain verify's rejection. The driver's pin join stops using `", "`.
2. `WP-195.md` says "narrowed" for P1-1, P1-2 and M4-R4, lists the open P1s against the table below, and names S2 and S5–S7 as successors.
3. Ledger rows for the three open emulators with "Fails closed: No (verify rejects)": `resolve_qualifier_post` with no answer (P1-b); per-unit namespace existence (P1-c); no stop-scope model (P1-e).

**Standing rule for 195 from here:** no round extends a function in §1's emulation lists. A new finding there turns that keep arm into a refusal (coordinator-sized) or waits for S5–S7.

**P2-1 does not block the merge** (the sweep's classes make P2 blocking for a planner) only because nothing consumes 195's plans before S2, and `lib/Support` was already uncurable without 194. It does block: any LLVM measurement quoted as progress, and the acceptance of 194's wiring. S2 is therefore next.

**Cost on `lib/Support`** (`llvm => acme`):

| | FR4 as merged | After S2 (estimate; S2 measures) |
|---|---|---|
| Reduced refusals | 12,728 | about FR3's 720, plus one block refusal per `Mixed` root block (bounded by the 195 files holding the 199 stayers) |
| `stay_not_honoured` events | 129,068 at rows; 145,092 of the guard's 258,136 with no pin | 0 at rows; block refusals only, each with pins |
| Curable by pins | no: MathExtras.h:774 and Alignment.h:1130 have no pin, and at least 1,326 reduced refusals name their stayers | yes, by staying whole blocks (expect `--max-pins` to stop it); the real cure is 194 wired |
| Existing `to` (`__gnu_cxx`) | 15,231 (+2,503, P3-1) | unchanged until S6 |
| Round 1 time, VmHWM | 18.5 s, 1.68 GB | lower: no per-row guard, no mover cache |

**Which P1 stays open until what:**

| P1 | Until | Interim state |
|---|---|---|
| P1-a (w-e1, w-e4, n-e9, n-e10), s6, w-e5 | S2 | carried; then block refusals that cure |
| P1-b (d-e1, d-e15) | S2b refusal; S5 for the edit | carried, then refused |
| P1-c (d-e12, d-e13) | KQ-A at the pin, S5 | carried. The naive image is a compile error, never a silent change |
| P1-d (e1f) | S2b refusal; KQ-B, S6 for precision | carried, then refused |
| P1-e (e1h, e1i) | WP-3886 (H3) and KQ-B, S6 | carried; silent value change that verify rejects |
| e1j, m3c, k1–k5, k10, c3d, mt-c3f (N-C1) | KQ-C, S7 (WP-196 narrows it first) | carried |
| e1d, f1c | WP-3849 at the pin, S6 | carried |

## §6 Packages (Q5)

Order: S1 → S2 (+S2b) → S3; S4 and S8 start now in parallel; S5, S6, S7 follow their Kiln pins.

| # | Package | When | Acceptance (review probes by name) | Deletes | Unblocks |
|---|---|---|---|---|---|
| S1 | **Carried tests, wording, ledger; merge 195** | now | §5 conditions; full gate on `main` after the merge | nothing | 194 and 196 stack |
| K1 | **KQ-A** (extends WP-3848), **KQ-B** (extends WP-3887), **KQ-C** (new, on WP-3696) sent with §4's texts | now | Kiln's acknowledgement of V1–V10, or amendments | — | S4–S7 |
| S2 | **195-B: placement at the fold** (§2): H, D-skip, pins from the members fact, `FoldOptions.wraps`; 09 §5.1/§5.2 and `spec/migrate.md` amended | now, after S1 | n-e13, n-e14: accepted, files as §2.2 says, verified. n-e8: block refusal, `pin legacy::m`, cures. w-e1, w-e4, n-e9, n-e10, s6, w-e5: block refusal, cure converges, cured image verified and compiles. n-e15: refused. s1–s5, v4a–v4c, w13, w14, w16, n-e1–n-e7, n-e11, n-e16, w-e2, w-e3, w-e6, w-e8: still refuse and cure in one round; w-e7, w-e9, w12, w15, w17, n-e12: unchanged. Fold unit tests for each row of §2.2's table and for H over a nested opening, a linkage block and a second observer. LLVM: 0 row-level `stay_not_honoured`; both P2-1 blocks `AllStayers`; block refusals counted, none `pin none`. Mutants: D-skip reverted; H skips nested openings; H reads one declaration per unit; linkage members skipped; `wraps` defaults to `Wired` | `stay_in_moving_block`, `stay_not_honoured`, `unit_holder`, `lexical_namespace`, `unit_decl`, `block_mover_pins`, `block_mover_pins_of_opening`, the `block_movers` cache, the `UNCURABLE` entries for the two skipped-group cases; **ledger row 96** | honest LLVM numbers; 194's wiring |
| S2b | **Two keep arms become refusals** (with S2's review): `verdict_ns_target` with `r_post` empty or `None` and the target under `from`; operator rows in `verdict_dependent` take P1-1's refusal | with S2 | d-e1, d-e15, e1f refuse; e1l, d-e9–d-e11 still verified. LLVM delta reported; if the first costs more than 50 reduced refusals it is dropped and stays carried | nothing | P1-b, P1-d no longer emitted |
| S3 | **WP-194 wired to the CLI** (`wraps: Wired`) | existing unit, after S2 | its own; plus the `wp194_world_*` ignored tests un-ignored; H holds on every wrapped image | the `Unwired` branch | `lib/Support` can converge |
| S4 | **`slip_kiln::postworld`**: the view builder from the basis, the two questions, `overlay`, one `NotRecomputed` channel, counters; behind a trait with a hand-built fake | now, parallel | view of A1, the wrap-run exception, a half-wrap (M4), a missing placement; `NotRecomputed` reaches the caller as a refusal | nothing yet | S5–S7 |
| S8 | **Row oracle** in the case driver and the corpus tier (§3.5) | now, parallel | 0 misses on the suite's verified images; every carried P1 above is reported by it | nothing | V9 measured |
| S5 | **195-K1: names on KQ-A** (arms E0–E3 for qualified names, components, using-declarators, directive and alias targets; the M4-R4 retarget edit; §3.4 pins) | KQ-A at the pin | d-e12, d-e13, d-e1, d-e15: edited to the fold's view or refused with Kiln-checked pins; d-e2–d-e6, d-e14, d-e16: no worse; b14, b24, b41, b42, wa1/wa2, v4k–v4x, c1h; `m4r4_world_retargeted_aliases` un-ignored; A1–A5 as Slip tests. Mutants: `NotRecomputed` read as `Same`; first candidate written unchecked; pins not overlay-checked; the view built from the stay set instead of placements (killed by n-e9 with H off) | the "names" list of §1; `block_moves`, `root_opening`, `dangling_target`'s search; **ledger rows 61, 63, 65**; causes `kiln/namespace-lookup`, `dangling_target` as a guess | M4-R4; P1-b, P1-c closed |
| S6 | **195-K2: calls on KQ-B** (operators, literal operators, implicit, ADL, dependent), on F1-ADL packages 3–5 | WP-3849, 3885, 3886, 3887 at the pin | e1f, e1h, e1i: refused with Kiln-checked pins (`stay` of `k` for e1h), cured images verified; e1a–e1e, e1m; e1d and f1c refused or kept correctly; e1k, mt-e2d kept; e1l verified; c2*, f1*, mt-c2*, mt-v2*; B1, B2. LLVM with `ZZ195B_TO=__gnu_cxx`: no more reduced refusals than with a fresh `acme`, or each extra one is a `Changed` | the "calls" list of §1; `verdict_operator`'s body; **ledger rows 62, 64**; cause `kiln/operator-candidates` | P1-d, P1-e, P3-1 closed; the migration with residents |
| S7 | **195-K3: unqualified names on KQ-C** | KQ-C at the pin | e1j, m3c, k1–k5, k10, c3d, mt-c3f, b26, v8; C1, C2; candidates (1) and (2) of §3.3 now reachable, edit count on `lib/Support` reported | the "unqualified" list of §1; `CaptureSource`; **ledger row 66**; WP-196's capture becomes a pin hint, not a judge | N-C1 closed; shorter spellings |
| S9 | **LLVM measurement** after S3, and again after S5 and S6: `lib/Support`, fresh `acme` and `__gnu_cxx`; every image verified; oracle 0; round time within +50 % and VmHWM within +15 % of FR4 | after each | the table of §5 re-measured | — | evidence for the migration |

The verify-U package takes d-e7 and d-e8 (I).

## §7 What I could not verify

- **WP-3848's actual signatures.** KQ-A is written as a contract its fix must meet. Whether its view is per declaration or per name today is unknown to me.
- **That the members fact has a row for every shape in P1-a.** I read that it is keyed by `namespace_scope_unit` per member declaration and records linkage blocks; I did not trace w-e1's out-of-line `S::f` or w-e4's friend-first `g` through `members.rs`. S2's tests decide. If one has no row, that is a members-writer defect (193k3's "one population"), fixed there.
- **Every LLVM figure in the "after S2" column.** Reasoned from re-check e's counts, not run. The number of `Mixed` root blocks is not in any log I read.
- **The cost of S2b's first refusal on LLVM;** hence its drop rule.
- **The function lists of §1** beyond the bodies named in the table: classified from names, doc comments and the sweep's list.
- **`relookup`'s cost at 9.1 M rows.** V10's fast path will rarely apply on LLVM, where almost every name is declared under `llvm`. S9's budget is the test; if it fails, the fix is a Kiln-side batch entry, not a Slip-side filter.
- **How WP-196's `capture(F)` (cross-observer, per file) and per-observer Kiln answers meet.** I ruled that disagreement surfaces as `contested`; S7 must measure how often.

## Kiln's answer (kiln-helper, 2026-12-01)

Kiln numbered the three requests:

| Request | Kiln WP | Notes |
|---|---|---|
| KQ-A | WP-3890 | Also covers reconciling with WP-3854's record → replay → compare design (its packages 3–4). |
| KQ-B | WP-3887 | |
| KQ-C | WP-3891 | WP-3696's frozen scope, inside 3854 package 3. |

A Fable reconciliation pass (design `wp_3890`) is running at Kiln. It covers:
- retarget vs respell;
- the `Answer` type vs 3854's;
- placed/overlay vs the edit list;
- V1–V10 against the standard;
- A1–C2.

WP-3848's refusals land first, in their current shape. Any change to the API shape will be announced before it lands.

Early amendments from Kiln:
- **V2:** where routes are recorded (WP-3885), `Same` also needs the same `found` per route (the shadow).
- **V4:** "precedes" means Kiln's program point, not byte order.
  - A complete-class context reads from the end of the class.
  - Per-specialisation rows and definition-context sets read the ordinary part at the definition and ADL at the point of instantiation.
- **V3:** becomes a corpus self-check lane.

## Kiln's reconciled design (WP-3890, 2026-12-01)

The design is on Kiln branch `ext/design-3890` (`12f974e76`), in `docs/design/replay-kq.md`. Its probes are in `docs/design/replay-kq/` and were compiled with clang 19 and clang 22.

Kiln adopts our shapes, with four changes:
- `NsView` is the only public constructor. Kiln lowers it to 3854's edit list.
- `retarget` stays as declared intent. Kiln checks it at the declaration's own row.
- `Spelling` and `overlay` are adopted. Kiln adds `spell()`, which returns the identifiers it judged. **Slip writes only what `spell()` returns.**
- `Answer` gets two more variants: **`Kept`** and 3854's open bits.

**Rules for Slip's engine (S4–S7):**
- **`Kept` is not `Same`.** It means `winner ∈ post ⊆ pre` without proof that overload resolution is unchanged. Kiln's counterexample v2a: moving only an `operator!=` flips `B{} == A{}` to the reversed candidate. The `operator==` sets stay equal and both images compile.
  - Arm E0 (keep) needs `Same`.
  - For a respellable row, `Kept` goes to arm E1 (try `lookup_as`).
  - Otherwise it is a refusal.
  - Fold holds (F1-ADL) may use `Kept` only for retention, never as proof.
- **V2 amended.** "Equal sets" also needs the [over.match.oper]/4 searches, declaration-level identity (v2b) and a clean ledger. Where routes are recorded, it also needs the same `found` per route.
- **V4 amended.** "Precedes" means the lookup-time mark. Whether a side exists comes from an opening header or an exception run.
- **V5 amended.** Inline is derived per side from the first header the image writes, not carried over. `InlineMismatch` covers only the ill-formed case.
- **V6 is conditional.** Other rows' answers hold only if each retargeted declaration's own row is `Same`. Slip must check those rows first.
- **V9 is conditional.** It holds only with no collisions, spellings from `spell()`, and retargets checked.
- **V10 amended.** Build cost also covers the path's direct members and ancestor namespaces. Rows are O(1) amortised per distinct name.
- **V11 (new): the collision scope.**
  - It is the M namespace's own scope only, **not** its inline set (probe k1).
  - Using-declarations count; using-directives do not.
  - Coupled bindings count: friends, block-scope `extern`, and classes introduced by an elaborated specifier (k4, k7).
  - The namespace-header rule applies.
  - It is enforced at the view (`collisions()`) and at the row (`NotRecomputed(Collision)`) until 3854 package 7.
- **V1, V3, V7 and V8** are confirmed.

**Repro answers that differ from ours.** Neither is ever `Same`.
- **A2** answers `Changed{lost: legacy}` at the first component, because no S side of `legacy` exists. The alias is the lost element only if part of `legacy` stays S before r1.
- **B2** also reports `lost:` the hider `legacy::operator+(Q, const char*)`.

**WP-3848 lands as is.** It is an end-of-unit set query, **not** relookup: on A1 view 1 it reports `legacy` as present. **Slip must never use it as a positional answer.**

**Critical path:** 3848 → the split view → relookup of names → one walk plus the namespace-level first component.
