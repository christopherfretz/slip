<!-- Design 232r (Fable, 2026-12-02), taken as the design. Proofs (clang 19, `cxx/RESULTS.txt`) and brief: branch `review-probes/design-232r` (c538ff94f). -->

# Design 232r: verify-U after two rounds of wrong answers

Designer: Fable, 2026-12-02. Unit: WP-232, PR #82, head `423098296`.
Read against: Slip `origin/main`, `origin/wp/232-verify-u`, `origin/wp/224-pb` (`6e0e90c04`), `origin/review-probes/232b`, Kiln `origin/main` `7725bc40e`.
Proofs: `.build/design-232r/cxx/` (30 sources, `sh run.sh` rewrites `RESULTS.txt`; clang 19, `-std=c++20`).

What I ran and what I did not: every clang result quoted below is in `RESULTS.txt`. I did not build Slip or Kiln. Statements about what the fold does on a case I did not find in a review log are read from `fold.rs` and marked "from the code".

## 0. Verdict and the decision of Q1

**Narrow, then split. Do not take the reviewer's minimal fix as written, and do not restructure the unit.**

Both wrong answers come from the same mistake: WP-232 let Slip decide something that only a lookup record can decide, and called the result fail-closed.

- **WA-A.** The friend keep exists only because verify rejects a correctly requalified template-id friend (the digest writes the written qualifier). The package covered a verify gap with a render rule that needs lookup. The reviewer's fix (respell `Specialization` rows) leaves a keep that reads "has a row with `qualifier: None`", which is how Kiln stores rows, not the binding rule. Kiln confirmed there is no binding-rule record on main.
- **WA-B.** Pass 5b changes which side a using-directive ends on to settle a bookkeeping collision. A directive has users in other blocks, and the fold has no record of them. "Make the empty root refuse" closes the reviewer's probe and leaves the same wrong image one step away: the pin path does it too (§3.2, proof `b2`, exit 1 becomes 2).

The decision:

1. **WP-232 fix round 2 is a deletion round** (Opus here, rule b). It deletes the friend keep entirely and removes every path by which `content_key_split` changes a directive's side. Nothing in it reads a lookup record or approximates one. It costs the 3 friend images (back to a pinned verify gap) and turns the directive collisions from "pin and converge" into a fold error. Both are refusals.
2. **The gap that caused WA-A is closed where it is**, in `slip_digest` (package FD-1): a friend's written form is digested by what it names, not by how its qualifier is spelled. That brings the 3 images back and also verifies `friend_spec_split` and `requalified_dependent_friend`. It needs no new Kiln record.
3. **Keeping a friend's spelling becomes a rule-engine rule on a Kiln row** (`friend_binding`, then Kiln's friend-on-P′ row). Until those rows exist, a marked friend is always requalified.
4. **Directive against user is one bug class (DU)**, and N-3, WA-B and `b2` are all instances. It cannot be decided from 3961 as landed (§3.4). It goes to Kiln as one request and comes back as one package (DU-1).

Why not the bigger structures the brief offers:

- *Friend keep from a Kiln query on P′, now.* 3848 does not cover friend declarators, and the follow-up row starts after #1020. Waiting for it blocks the unit for no gain: requalifying is right wherever the image is well-formed, and FD-1 makes it verify.
- *Content units owned by (file, unit id), now.* P-b's function already gives file-scoped ids to the TU-local ones, and round 2 must use it (§3.1). Extending file scope to every content unit changes unit identity in the trusted base to reduce a refusal I expect to be near zero on LLVM. It is package CS-1, held until the corpus asks for it (§5.4).

Weighing: correctness is served by deletion (no decision left to get wrong). The LLVM date is served because round 2 needs no Kiln work and no pin move. Quota is served because round 2 is small and FD-1 is one neon package.

## 1. Q1 in one table

| Option | Verdict | Reason |
|---|---|---|
| Reviewer's minimal fix | No | Leaves a keep keyed on row storage; leaves `b2` |
| Friend keep from P′ query | Later (rule engine) | Row does not exist; not needed for correctness |
| Delete the keep, fix the digest | **Yes** | No lookup in Slip; the images verify by FD-1 |
| Empty root refuses | Not enough | Pin path has the same defect |
| No collision path moves a directive | **Yes** | Proofs `b1`, `b2` |
| File-scoped ids for all content units | Held (CS-1) | Trusted-base identity change; evidence first |

## 2. Q2: friend declarations

### 2.1 What the language does (clang 19)

| Proof | Shape | Result |
|---|---|---|
| `a1` | template-id friend, all move, dependency declares `acme::inner::g` | pre 1; kept 3; requalified 1 |
| `a2` | the same friend requalified, dependency declares a more constrained `acme::g` | pre 1; requalified **5** |
| `a3` | plain friend, class and function move together, dependency has other `f` overloads in `acme::inner` and `acme` | pre 1; kept 1 |
| `a3s` | plain friend function template, class stays, function moves | pre 1; kept **3**; requalified 1 |
| `a4` | plain friend in `N`, function declared in inline `N::I` | ill-formed: the friend declares a new `N::f` |
| `a5` | qualified friend definition | ill-formed |
| `a6` | `friend X;` with no class-key, dependency declares `acme::inner::X` | pre 1; kept 3; requalified 1 |

Three facts follow.

- A plain unqualified friend (function, function template, `friend class X;`) binds in the innermost enclosing namespace by signature. Kept on one side it cannot be captured (`a3`). Kept across a split it silently declares a new entity (`a3s`).
- A template-id friend and a `friend X;` use ordinary lookup. Kept, they can be captured (`a1`, `a6`).
- **Requalifying is not a capture test either** (`a2`): the qualified template-id deduces against every template of that name in the destination, and a more constrained arrival wins. This is design 09's arrival class (S5, R6b), not a friend rule. Only digest equality on the found set shows it, which is why FD-1 writes `found` by referent.

### 2.2 The rule (replaces 09 §7 U4's second sentence; full text in §6.1)

Inputs are Kiln records only: `FriendTarget`, the `FriendForm` row, the entity's redeclaration chain, and the rows requested in §7.

| Shape | Binding rule | Today (Slip's pin) | With `friend_binding` | With the friend-on-P′ row |
|---|---|---|---|---|
| Qualified (`friend void legacy::f(T);`, `friend class legacy::X;`) | qualified | R3: respell by referent | same | same |
| Plain (`friend int f(S);`, `friend class X;`) redeclaring an earlier declaration | innermost namespace | requalify | keep iff class and entity end on one side; else requalify | same |
| `constexpr`/`consteval`/`inline` plain (`Function` row, no qualifier) | innermost namespace | requalify | as plain | same |
| Function template (`template <class U> friend int h(U);`) | innermost namespace | requalify | as plain | same |
| Template-id (`friend int g<>(C);`, `Specialization` row) | ordinary | requalify | requalify | keep iff the row's answer is the image of the pre-image entity (or found set); else requalify |
| `friend X;`, `friend X<int>;` (no class-key) | ordinary | requalify | requalify | as template-id |
| In a class template (`DEPENDENT` row) | as its form, per specialisation | requalify by the mark; the rule engine requalifies only when every `found` template has one home namespace and one side, else `refuse`, pin set the class and the found templates | same | as its form, compared on the found set |
| Macro-written | as its form | the edit is the macro tier's (09 §9): one edit per text, refused when two expansions disagree | same | same |
| Class stays, target moves (or the reverse) | any | requalify (`a3s`) | requalify | requalify |
| First declaration is the friend (hidden friend, friend-first) | innermost namespace | never edited: tied to its class (S7, unchanged) | same | same |
| Friend definition of an earlier-declared function | innermost namespace | cannot be qualified (`a5`): the entity is tied to the class as a friend-first entity is | same | same |

**Interim fail-closed rule, in force from round 2:** a friend declaration that names an earlier-declared entity under the rule root is requalified from the root by its referent. Nothing is kept. Where the requalified form is ill-formed the post-image does not parse and verify rejects it.

The reference render follows the first column only. It never keeps a friend: it has marks, and a mark is requalified. The keep columns are the rule engine's (design 09 M4-R4), which is the one implementation.

The friend-definition row is new. `int f(S); struct S { friend int f(S) { return 1; } };` has a mark-able earlier declaration and cannot be qualified. It is tied to its class exactly as a friend-first entity is (extend the S7 tie to "a friend declaration that is a definition"). I did not check whether today's extract ties it; round 2 adds the test, and if the extract does not, it is a finding for the rule-engine queue, not for round 2.

### 2.3 FD-1: the digest writes what a friend names

Today `own_spelling::write_unresolved_friend_form` writes `opt(qualifier.is_some())` and the written specifier, and `operands::friend_form` scans the qualifier. So `g<>` and `::acme::g<>` differ although `found` and `entity` are equal (`friend_spec_split`: `derived_changed <operands>`; `requalified_dependent_friend`).

The rule for FD-1:

- A friend-form row contributes: `kind`; `EVERY_SPEC`; `DEPENDENT`; `entity` and the sorted `found` set, by referent; `args` as written; own heads; trailing requires-clause; and **the type components of the qualifier** (their expressions matter per specialisation, Kiln §23).
- It does not contribute: whether a qualifier is written, its namespace components, or `GLOBAL`. Those are spelling, and go to the unit's own-spelling list as the resolved path already does.
- `operands::friend_form` scans the qualifier's type components only.
- Kiln records `found` for both spellings (`friend_spec_lookup(name, d.qualifier)`, `kiln_sema/src/class/friend.rs` near 1371 at `7725bc40e`), so no Kiln change is needed.

Soundness: for a template-id friend the meaning is fixed by the found templates, the written arguments and the declared type. Two spellings with one found set and one entity mean one thing. A capture changes the found set (`a1`: `{acme::inner::g}` against the image of `{legacy::g}`; `a2`: two templates against one), so it is rejected. An added candidate that would lose the deduction is also rejected: over-refusal, never acceptance.

**Coordinator rulings after the WP-238 review (2026-12-02):**
- **The namespace qualifier is dropped only for `Specialization` rows.** For a qualified non-template-id friend (`Function` or function-template row, `DEPENDENT` or not), the qualifier's namespace is the referent. clang binds each specialization by qualified lookup there, and `entity` is only a one-candidate hint (`None` with no single candidate). So those rows keep writing their canonical qualifier (review V1: `friend int ::acme::h(T);` against `::other::h(T)` was equal and is a wrong image).
  - The soundness argument above covers template-id friends only.
  - A later Kiln record of the qualified lookup set for `DEPENDENT` `Function` rows would let these rows be read by referent too.
- **`found` is written only on the unresolved path.** A resolved row already names its specialization: an arrival that changes the winner changes `entity`, so `found` adds no soundness there. It would newly reject a right image in the two-view case: a dependency keeps a losing `legacy::g` in the old root (review N1, `two-view-dep-loser-right`).

FD-1 is trusted base. It gets wrong-image fixtures for `a1`, `a2`, `a6` and the existing `captured_by_global` pair, and un-ignores `wp232_requalified_dependent_friend_right`.

**A fix-up finding outside this unit:** `own_spelling::resolved_friend_fn_template` (WP-211, on main) decides in Slip whether a qualified and an unqualified friend name one template, with `lookup_local` and inline-namespace reasoning. It is ledger row 34's class. `friend_binding` removes it (package FD-2, §5).

## 3. Q3: content-keyed units

### 3.1 Identity and ownership

- **Identity.** A content unit's id is what P-b's `unit_id_of` gives, through `Keys::unit_id_and_file`, and nothing else. In a named namespace that is its `KeyId`. TU-local (inside an unnamed namespace, or the internal-linkage object of a `static union`) it is `local_unit_key(KeyId, file)`.
- **What round 2 changes.** `members.rs` records for each unnamed unit its raw key and two flags, `tu_local` (from `query::is_tu_local`) and `using_directive` (from Kiln's `DeclKind`). The fold exports a TU-local one to `StaySetPart.local_kept` as `(key, file)` over the blob's file, as it does for TU-local entities, and a program-wide one to `kept`. The extract fails closed (`unit_unknown`) if `unit_id_and_file` names another file than the opening's. This closes review Q7: the 4 tests it lists stay green after P-b.
- **Ownership.** A content unit belongs to the opening that writes it, at its span. Its side is positional: it stays iff its text stays (an `AllStayers` root, or inside a `StayerRun`). It has no stay reason of its own, is never a pin, and is never tied (09 M6, unchanged).
- **Collision.** Two copies collide when they have one unit id, one stays and one moves. Verify maps a key to one side, so it cannot hold both.

### 3.2 The collision rule

The kinds differ in one way. A `static_assert`, a file-scope `asm` and a consteval block have no users: where they end changes nothing (`b3`). A using-directive has users in every later block of its namespace, in every file.

| Proof | Plan | Result |
|---|---|---|
| `b1` (reviewer's WA-B) | pre | 1 |
| | fold keeps the directive-only root | **2** |
| | positional image (each copy goes with its block) | 1 |
| `b2` (mine: the pin path) | pre | 1 |
| | `content_key_split` pins `M`, its root stays, `k` in a third block moves | **2** |
| | positional image | 1 |
| `b3` | a `static_assert`-only root kept whole | 1, same as pre |

`b2` is from the code: Pass 5b pins the root's subtree movers, the next round makes that root `AllStayers`, and nothing looks at the third block. I expect verify to report `changed legacy::k()` as it does for `b1`. Round 2 lands it as a test either way.

For a directive the only effect-preserving image is the positional one, and that is the image verify cannot be told about. So:

> **Rule C.** `content_key_split` never changes the side of a using-directive.
> 1. Colliding ids are kept out of the kept export (as today).
> 2. If the colliding unit is not a directive, and the root that the pins would turn `AllStayers` holds **no** using-directive of any key: pin as today (span movers, else the root's subtree movers; a root with no mover is kept whole).
> 3. Otherwise the fold fails closed: `FoldError::ContentKeySplit { id, staying: (file, lo), moving: (file, lo) }`. No pin, no kept root.

Clause 2's "no directive of any key" matters: pinning a root for a `static_assert` collision would flip an unrelated directive in that root, which is `b2` again.

The error text names both copies and the repair: remove one copy by hand, or make the two blocks end on one side by policy. It is terminal on purpose. A pin cannot cure it, and an image that is known to be unverifiable should not be written.

**Over-refusal.** The reviewer's `zz232b_over_refusal` is a directive collision. Under Rule C it is a fold error, which refuses more, not less. That is the right direction until verify can hold a split: the split image is correct in that probe only because no third block uses the directive, and the fold cannot know that. The non-directive kinds keep today's pin sets. Refusing the minimum is package CS-1 (§5.4).

### 3.3 The DU class

**Directive/user split (DU):** a using-directive ends on one side while a unit that finds a name through it ends on the other.

| Instance | Directive | User | Outcome (clang 19) |
|---|---|---|---|
| WP-228 N-3, plain (`b4`) | moves | stays, names a type | ill-formed |
| N-3 with a call (`b5`) | moves | stays, calls | 1 becomes **2**, silent |
| WA-B (`b1`) | kept by the fold | moves | 1 becomes 2 |
| pin path (`b2`) | kept by a pin | moves | 1 becomes 2 |

The first two are positional: the plan did nothing unusual, and they are accepted as pinned under the WP-3961(b) ruling. The last two are made by the fold. Round 2 removes the fold-made ones (Rule C). Every other refusal kind that pins a root also flips its directives; that is positional DU by another cause and stays in the pinned class until DU-1.

The repair is design 09's and does not change: a name whose directive no longer applies is qualified by R4 (`b4`, `b5`: requalified, exit 1), and an operator that cannot be qualified is `operator_split`. What is missing is the record that says which directives a name went through.

### 3.4 Can N-3 be decided from 3961's `route_udirs`?

**Only for calls.** At `7725bc40e` a route set exists on unqualified calls, operators, literal operators and the token-less lookups, and `route_state` is `NotInScope` for every other row (Kiln `spec/ast.md` §18.16.1). The plain N-3 shape names a type (`E`), and WP-228's original names a namespace (`inner`). Those rows have only `using_directive(id)`: the innermost link of the first chain the walk reached (§18.7.3).

That is not enough to keep a name. With `using namespace b;` and `b` holding `using namespace a;`, the innermost link can stay while the entry directive moves. It is enough to qualify (qualifying is always right), but a rule that qualifies every name found through any directive is not the design.

So N-3 stays pinned rejected, with the plain shape as a live test, until Kiln records a full path on every row that has a directive (§7, request 3). Then DU-1 decides it, for the rule engine and the reference render alike:

> A name found through directives `D1..Dn` (entry first) is kept iff every `Di` under the rule root ends on the side of the name's context, the referent's post-image namespace is the one `Dn` nominates post-image, and the first identifier is not in `capture(F)`. Otherwise R4 (or R3 for a qualified name whose scope holds the directive), and `operator_split` where neither can be written.

## 4. Q4: how each finding closes

| Finding | Bug class | Closes by | Proof | Variants for implementer and reviewer |
|---|---|---|---|---|
| WA-A | Slip decides lookup from how a record is stored | no keep in the render; FD-1 | `a1`, `a6` | friend in a class template; `friend X;`; `friend X<int>;`; operator template-id (`operator==<>`); target reached through a using-declaration; class in an inline namespace |
| (mine) | destination arrival beats a requalified name | FD-1 writes `found` by referent | `a2` | arrival more specialised by partial ordering; arrival in an inline namespace of the destination |
| (mine) | a kept innermost-rule friend across a split | no keep now; side test when the keep returns | `a3s` | `friend class X;` split; class moves and function stays |
| WA-B | a collision path changes a directive's side (DU, fold-made) | Rule C | `b1` | directive-only nested opening; the two copies in two files; copy written by a macro |
| (mine) | the same, through the pin path | Rule C | `b2` | span-mover pin (macro writes directive and class); collision of a `static_assert` in a root that also holds a directive |
| MF, KM2 | a pending Kiln fix with no live pin | two live tests assert today's rejection (`stale … left`), named for KM2 | — | `asm` in a nested opening |
| N, over-refusal | verify cannot hold a split key | stated limit; CS-1 on evidence | reviewer's exit 0 | — |
| N, plain N-3 | DU, positional | live pinned test, class `directive_user_split`; DU-1 | `b4`, `b5` | call (silent), type (ill-formed), namespace name, transitive directive |
| N, `friend_spec_split` | digest writes spelling where it should write the referent | FD-1 | reviewer's `static_assert` | dependent and non-dependent; leading `::` or none |
| Q7 | two functions giving one unit's id | `unit_id_and_file` only (§3.1) | — | anonymous union in an unnamed namespace; the same directive in the unnamed namespaces of two files (no collision); twice in one file (collision) |

`a4` is not a finding against Slip. It is a question for Kiln (§7, request 1).

## 5. Q5: packages

### 5.1 Order

1. **P-b merges** (as planned).
2. **WP-232 fix round 2** starts now on `wp/232-verify-u`, Opus here. It merges main after P-b, does the Q7 reconciliation, and regenerates `relocate_render.p1` with `SLIP_P1_LIST=1` over P-b's 20 `I_` pins. It needs no Kiln record and does not wait for a pin move.
3. **WP-233, then WP-237** (pin to `7725bc40e`), neon, in parallel with 2. Whichever of 2 and 3 merges second merges main and regenerates the pin file. Round 2 touches no Kiln API that 3961, 3959 or 3965 change.
4. **FD-1**, neon, can start today from main; it does not depend on 2. It merges after 2 so that the friend pins it retires exist.
5. **FD-2, DU-1** wait for Kiln (§7). **CS-1** waits for evidence.

### 5.2 WP-232 fix round 2 (Opus; S)

Scope, all of it:

- `relocate_render.rs`: delete the friend keep and every read of `friend_forms` in the render. A marked friend is requalified like any mark.
- `fold.rs` Pass 5b: Rule C. Delete the empty-mover fixed point. Add `FoldError::ContentKeySplit`.
- `migrate.rs`, `members.rs`: the unnamed entry becomes `UnnamedUnit { lo, hi, key, flags }` (§6.2); TU-local ones export to `local_kept`.
- Spec and ledger text of §6.
- The pin file: the 3 friend images return to `requalified_dependent_friend`; N-3 pins take the class `directive_user_split`.

Tests, permanent and non-`zz` (each reviewer probe by its own name without the prefix):

- Friends: the three capture probes (assert `::acme::g<>(C)` in the post-image; the `static_assert` one compiles pre and post), `friend_spec_split`, `friend_in_macro`, `friend_function_template`, and mine: `a3` (both move), `a3s` (split), `a6`, and the friend definition (`a5` shape, with what the extract does recorded).
- Collisions: `empty_root_overload`, `empty_root_kept` and `b2` expect `FoldError::ContentKeySplit`; both controls verify; the macro-written directive collision expects the error; the `static_assert`, `asm` (`extern "C++"`) and consteval collisions still pin and verify; a `static_assert` collision in a root that holds a directive expects the error.
- `over_refusal`: expects the error, with a comment naming CS-1.
- N-3: `nested_allstayers_in_mixed` and its `_copy` pinned rejected; `b5` pinned rejected by verify (`changed`).
- TU-local: the Q7 list stays green; the two-file and one-file unnamed-namespace cases of §4.
- KM2: two live tests for the direct `asm`.

Mutants, each killed by a named test:

| Mutant | Killed by |
|---|---|
| any friend keep reinstated (row with no qualifier, same side) | `friend_spec_captured_by_destination` |
| empty-mover root kept whole | `empty_root_overload` |
| directive collision takes the pin path | `b2` |
| the `using_directive` flag dropped | `b2` and the mixed-root test |
| clause 2's "no directive in the root" dropped | the mixed-root test |
| TU-local unit exported by raw key | the anonymous-union tests |
| collision compared on raw key for TU-local units | the two-file unnamed-namespace test |
| colliding id exported as kept | the 7 collision tests |
| non-directive pin path removed | `collision_static_assert_split_blocks` |

Stop conditions:

- A fourth friend image stops verifying beyond the reviewer's 3: report it with the image, do not restore a keep.
- A collision test that pinned and verified now fails for a non-directive kind: stop, it means Rule C's clause 2 is wrong.
- `b2` verifies as written (the fold does not do what I read): keep the test as a verified control, keep Rule C, and say so in the handback.

### 5.3 FD-1 (neon; M; trusted base, Opus review before merge)

Scope: §2.3 in `own_spelling.rs` and `operands.rs`, the digest spec text of §6.4, wrong-image fixtures. Tests: the pairs of §2.3 equal; `a1`, `a2`, `a6` and `captured_by_global` rejected; a qualifier with a type component (`Bq<sizeof(…)>::`) against `Bq<8>::` still differs. Mutants: found set not written; entity not written; type components dropped; `args` dropped. Neon runs its own variants of the class "digest writes spelling where it should write the referent" and lists them. Stop: any pair that is equal by FD-1 and that clang 19 distinguishes.

### 5.4 Later packages

- **FD-2** (after Kiln's `friend_binding`): replace `resolved_friend_fn_template` and ledger row 34 by the row; give the rule engine U4's keep for the innermost rule.
- **DU-1** (after request 3): R2(c) and U1 from full directive paths; N-3 pins retire.
- **Friend keep for ordinary lookup** (after the friend-on-P′ row): the last column of §2.2.
- **CS-1** (on evidence): let verify hold a split content key, or scope every content unit's id by file. Trigger: the LLVM survey counts any `FoldError::ContentKeySplit` or any provisional collision, or more than 20 `content_key_split` pins. (Review 243 SF-2: since WP-243 a round with a block refusal raises no `ContentKeySplit`, so the survey's round 0, which refuses on any large tree, reports the collisions it reads there as provisional, `spec/migrate.md` §10.) It gets its own Fable design; it changes unit identity in the trusted base.

### 5.5 Cap

Round 2 is the last fix round of WP-232. Re-check c may return MERGE, or FIX with MF or N items only (one closing commit). **If re-check c finds a wrong answer, there is no round 3:** Pass 5b becomes "every collision is `FoldError::ContentKeySplit`", the render keeps nothing (already true), the unit merges as the P1 kept export alone, and the remainder returns to design. That fallback is decided here so that trigger (d) is not reached.

## 6. Q6: replacement text

### 6.1 Design 09 §7, U4

Replace from "An **unqualified** friend declaration that **redeclares**" to "because the entity has an earlier declaration." with:

> An unqualified friend declaration that names an entity declared earlier binds by one of two rules, which Kiln records (`friend_binding`): **the innermost enclosing namespace** (a function, a function template or `friend class X;` without a template-id: [dcl.meaning]) or **ordinary lookup** (a template-id, [temp.friend]/1.3, and a friend type written without a class-key). Under the innermost rule it is kept iff the class and the entity end on one side, and is otherwise respelled with a qualifier. Under ordinary lookup it is kept only when Kiln's answer for the declarator on the post-image is the image of the entity it named, and is otherwise respelled. Until Kiln gives both records nothing is kept: the declaration is respelled from the root by its referent (design 232r). A respelled template-id friend can still bind an arrival in the destination; that is S5's and R6b's class and is shown by digest equality on the found set. A friend declaration that is a definition cannot be qualified and ties its entity to the class as a first declaration does.

### 6.2 `spec/migrate.md`

Grammar, replacing the `unnamed` line and adding one:

```
                    unnamed:           list<UnnamedUnit>     iff flags bit 3: non-empty; strictly ascending by (lo, hi, key)
UnnamedUnit   := lo: uv, hi: uv, key: digest, flags: u8   body_lo <= lo < hi <= body_hi
                                                          bit 0 `using_directive`; bit 1 `tu_local`; bits 2..7 zero (malformed otherwise)
```

Replace the paragraph "`unnamed` (WP-232, FR1 R3 & R5) … A blob written before the field has bit 3 clear." with:

> `unnamed` (WP-232): the keyed units of the opening that are never stayers by themselves (`09` M6): a namespace-scope using-directive, `static_assert`, file-scope `asm`, consteval block, and the unnamed object of an anonymous union. `key` is the unit's `KeyId`. `tu_local` is `query::is_tu_local` of the unit; its unit id is then `local_unit_key(key, file)` with `file` this blob's file (`model.md` §3.1), and the extract fails closed (`unit_unknown`) when `unit_id_of` scopes it by another file. `using_directive` is Kiln's declaration kind. The units are recorded apart from `members`: they change no disposition.
>
> A unit **stays** iff its text stays: its root is `AllStayers`, or its span lies in a `StayerRun` of a `Mixed` block that is not refused. A staying unit is exported: to `StaySetPart.kept` by key, or to `local_kept` by (key, file) when `tu_local`.
>
> **Collision (design 232r, Rule C).** Two units of one unit id, one staying and one moving, cannot both be declared. The id is kept out of the export. If the moving unit is not a using-directive, and the root its pins would keep holds no using-directive, each moving copy refuses with `content_key_split` (`BlockRefusalKind` 6, `Reason` 30), pinning the movers at its span, else the movers of its root's subtree; a root with no mover is kept whole. Otherwise the fold fails with `FoldError::ContentKeySplit`, naming the unit id and the file and offset of a staying and of a moving copy: a using-directive's side decides what later blocks of its namespace find, and no record lists them, so the fold neither pins nor keeps a root to settle it. No name is matched; a unit with no key stays out. A blob written before the field has bit 3 clear.

In §5.2, replace "recorded in `entries` with `S7Primary` when absent" by "recorded in `entries` with `S7Primary` when absent; a `tu_local` unit goes to `local_kept` with its file".

### 6.3 `spec/edits.md`, Reason 30

> `content_key_split` = 30 (WP-232): two content-keyed units of one unit id, neither a using-directive, lie across a stay/move split in roots that hold no using-directive; the fold keeps the id out of the kept export and pins the moving copy's movers (`migrate.md` §2.2). A split that involves a using-directive is not a refusal with pins: the fold fails (`FoldError::ContentKeySplit`).

### 6.4 `spec/digest.md` (FD-1), the friend-form rule

> A friend-form row is written by what it names: its kind, `EVERY_SPEC`, `DEPENDENT`, its entity and its found set by referent, its template arguments as written, its own heads, its trailing requires-clause, and the type components of its qualifier. Whether a qualifier is written, its namespace components and a leading `::` are spelling and are not in the unit's digest: `friend int g<>(C);` and `friend int ::n::g<>(C);` are equal exactly when they find the same templates and name the same one.

### 6.5 Ledger (`docs/requests/kiln-workarounds.md`)

| # | Kiln defect | Reproduction | Slip location | How to remove | Fails closed | Added |
|---|---|---|---|---|---|---|
| new | **No record of the rule a friend declarator binds by.** A `FriendForm` row exists by what was written, so "no qualifier" covers both the innermost-namespace rule (`constexpr`/`inline` friends) and ordinary lookup (template-ids). Kiln offers `friend_binding`. | `a1`, `a3s` of design 232r | none: nothing is kept (`relocate_render.rs`); 09 U4 as amended | `friend_binding`, then FD-2 | Yes: every marked friend is requalified | 232r, 2026-12-02 |
| new | **No answer for what a friend declarator binds on the post-image.** WP-3848 covers qualified names only. | `a1`, `a2`, `a6` | none: a template-id friend is always requalified | Kiln's friend row after #1020 | Yes | 232r, 2026-12-02 |
| new | **A directive path only on call rows.** Other rows found through a using-directive name the innermost link of one chain (§18.7.3). | `b4` | none: N-3 pinned rejected, class `directive_user_split` | request 3, then DU-1 | Yes: the post-image does not parse, or verify reports `changed` | 232r, 2026-12-02 |
| 34 | (existing) add to "How to remove": `friend_binding` (FD-2); `own_spelling::resolved_friend_fn_template` is the same stand-in in the digest | | | | | |

## 7. What goes to kiln-helper now

Each item stands alone. All sources compile with clang 19 as stated.

**Request 1: `friend_binding(d)` (accepting your offer). Small.**

For every `Friend` declaration, patterns and instantiations: `friend_binding(d) -> { rule, bound: Option<DeclId>, introduces: bool }`.

- `rule`: `InnermostNamespace` (unqualified function, function template, or `friend class X;` with no template-id: [dcl.meaning]; for a local class, the innermost non-class scope), `Ordinary` (a template-id, [temp.friend]/1.3; and a friend type written with no class-key, `friend X;`, `friend X<int>;`), `Qualified`, `EnclosingClass` (your WP-3737 case), and whatever else you need for special members. An explicit enum: Slip must not derive it from whether a row or a qualifier exists.
- `bound`: the declaration the rule bound to, first declaration. With `DEPENDENT` it is the candidate, as `FriendForm::entity`.
- `introduces`: the innermost-namespace check found no earlier declaration and this friend introduces the entity.
- Friend types too, not only functions.

Repro for the two rules giving different results:

```cpp
namespace acme { namespace inner { template <class U> constexpr int g(U) { return 2; } } }
namespace acme {
template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
namespace inner { struct C { friend constexpr int g<>(C); private: int p = 1; }; }   // Ordinary: binds acme::inner::g
}
int main() { return acme::g(acme::inner::C{}); }   // clang 19: exit 3
```

```cpp
namespace acme { template <class U> constexpr int h(U u) { if constexpr (requires { u.p; }) return 1; else return 3; } }
namespace legacy { struct C { template <class U> friend constexpr int h(U); private: int p = 1; }; }  // InnermostNamespace: introduces legacy::h
int main() { return acme::h(legacy::C{}); }        // clang 19: exit 3
```

**A question with it.** Your note says the innermost-namespace check "includes inline-namespace members". clang 19 does not treat it so:

```cpp
namespace N { struct C; inline namespace I { int f(C &); }
struct C { friend int f(C &); private: int q = 1; };
inline namespace I { inline int f(C &c) { return requires { c.q; } ? 1 : 3; } } }
int main() { N::C c; return N::I::f(c); }
```

clang 19: `error: 'q' is a private member of 'N::C'`. The friend declares a new `N::f` and does not redeclare `N::I::f`. What does Kiln do with this file? If it accepts it, please treat it as a defect; Slip's digest assumes clang's reading.

**Request 2: the friend row on P′ (shape for your follow-up after #1020).**

Query: a friend declarator `d` of the pre-image, the view P′, and an optional hypothetical qualifier `Q` (a namespace of P′, with or without a leading `::`), meaning "as if the declarator were written `Q::name`". Answer: `{ rule, entity }` | `Found(list)` for a `DEPENDENT` template-id (the function templates lookup finds on P′) | `NotFound` (it would introduce a declaration; with `Q`, ill-formed) | `Ambiguous` | `Refused`. Contract as 3848: P′ well-formed and the answer not `Refused` implies the answer is what a plain parse of P′ binds.

Slip asks it twice per friend: as written (may the spelling be kept?) and with the destination qualifier (does the requalified form bind the moved entity?). The second must do the declaration matching of [temp.deduct.decl], not only the qualified name lookup. Repro, where the requalified form binds an arrival:

```cpp
namespace acme { template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; } }
namespace acme {
template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
struct C { friend constexpr int ::acme::g<>(C); private: int p = 1; };
}
int main() { return acme::g<acme::C>(acme::C{}); }  // clang 19: exit 5, the constrained template is the friend
```

Expected answers: the first repro of request 1, as written on P′: `acme::inner::g` (not the image of `legacy::g`, so Slip requalifies). The second, as written: `NotFound`. This one, with `Q = ::acme`: the constrained template, or `Found` of both.

**Request 3: a full directive path on every row found through a using-directive.**

3961's `UdirPath` is on route sets, so only on unqualified calls, operators, literal operators and the token-less lookups. Every other row (a type name, a namespace name, a variable, a qualified name whose scope holds the directive, [namespace.qual]/2) has `using_directive(id)`: the innermost link of the first chain. Please give those rows the path too: `udir_path(id) -> &[DeclId]`, entry directive first, in 3961's order and with its fail-closed flag. One complete path is enough for Slip's use (the first reached); all paths are welcome.

Repro (a type name; `route_state` is `NotInScope` today):

```cpp
namespace ext { struct E { int e; }; }
namespace legacy { namespace hub { using namespace ::ext; } using namespace hub; struct S { E x; }; }
int main() { return legacy::S{{1}}.x.e; }
```

Wanted for `E`: `[using namespace hub; (in legacy), using namespace ::ext; (in hub)]`. Today: the second only. Slip's use: when a migration moves `using namespace hub;` to another namespace and `S` stays, `E` must be qualified; with the innermost link alone Slip cannot see that the entry directive left.

**Not new:** KM2 (`parse_file_scope_asm` records no declaration extent) stays open as filed.
