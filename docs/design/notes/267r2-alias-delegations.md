# Design 267r2: a keyed substitution is one unit per key, and a key that is not whole refuses

- Date: 2026-12-05 (01:25 ET)
- Addendum to: design 267r (`docs/design/notes/267r-rows-for-names.md`), after re-check 2 of WP-267 (WA-A; trigger (a))
- Supersedes: 267r §4 ("form A keeps the frozen walk"), 267r §10's sentence on 231r §3.4 (line 429), and the Stop 2 ruling "ship A, park B"
- Read: PR #114 head `9e0a8c637`; `86c036299` (`wp/267-form-b`); `review-probes/267r2` `49ce0fd1f`; WP-291's branch; Kiln `origin/main` `444a6c6db` (`spec/ast.md` §18.9.2, §18.14, `templ/class.rs` `alias_template_type`, `written_refs_subst.rs`); Kiln `origin/ext/wp-4465` `a3a5a532a`
- Run: clang++-19 only (`267r2-cxx/prove.py`, 22 cases, `267r2-cxx/proofs.txt`, all "MEANING CHANGED"). No cargo, no Slip, no Kiln binary. What Kiln records is read from its spec, code and the golden `subst-account-delegations.refs`, and is marked "read, not run" where it matters.

## 0. The answer in one page

**The class.** A binding made in a substitution that Kiln keys *by the template* (Kiln §18.9.2: an alias template's type-id, a default template argument, a constraint) is compared as a set over that template's substitutions, or, when a match delegates to it, not at all. WA-A is the alias member of the class. The default-argument and constraint members are proved here too (`267r2-cxx/move_default_plain`, `move_default_in_match`, `move_concept_plain`, `move_concept_in_match` and 6 more).

**Two rules close it.**

1. **A key that Kiln does not call whole refuses.** Every substitution unit is indeterminate unless `SubstKey::unaccounted() == Some(0)`. This is form B's clause. Form A ignored it, and that is the whole of WA-A inside a match: Kiln said `unaccounted=1 (unlinked_alias)` and Slip did not listen.
2. **One unit per committed key, of every kind Slip reads, named by the key's identity.** An `Alias` key (and a `DefaultArg` key) gets a substitution unit of its own: its root, its rows, its account. A unit that delegates writes the identity of each target, never the target's content. Two users of `R<n1::A>` name the same unit; it is written once because Kiln commits one key per identity. Set semantics end because the unit's key holds the arguments.

**The plain use (`move_plain`) is the same unit.** Nothing new is built for it in Slip. What is missing is the key: Kiln main commits an `Alias` key only when a recording key scope delegates to the alias (`templ/class.rs`: `need_alias_key = active && !linked`). Request KR-267r2-1 asks for the key at every completed concrete non-trivial alias substitution. `move_plain` flips at that pin move.

**What I do not build:** a Slip guard for the plain use. The only sound one refuses every alias template that has a template-keyed row, which is every translation unit that includes `<type_traits>` (`enable_if_t`, `remove_reference_t`, `_Require`). Any narrower predicate needs Slip to reason about which alias bodies can permute, which is emulation. So `move_plain` and its default-argument and constraint siblings stay what they are on main today (a named limit with a tripwire pin) for the days until Kiln keys them. **The coordinator should tell the operator that in those words.**

**Decisions on the brief's items:**

| Item | Decision |
|---|---|
| 1 Delegation following | Per-key units plus a sorted set of identity edges in the delegating unit. Linked-trivial is an edge of its own tag. Unlinked refuses. |
| 2 Alias units in general | Owned by WP-267's `subst.rs` (the same code as the delegation targets). Closed for alias templates by KR-267r2-1 and a pin move; for default arguments by KR-267r2-2; for constraints by Kiln WP-3550 stage 2. `spec-rows-set-semantics` narrows kind by kind and is struck when the third lands. |
| 3 Form B | Returns now, in fix round 3, not after WP-4465. The criterion that parked it was reach. Its cost is the same 123 translation units the WP-291 sentinel refuses anyway. |
| 4 The `kind` sentinel | Kept as it is at WP-291. Narrowed to the kinds with no reader when the follow-up package reads `Alias` (and `DefaultArg` at the WP-4465 pin). Permanent after that as the tripwire for a new kind. |
| 5 Re-check 2's findings | §6. SF-2's narrowing is rejected. |
| 6 Completeness check | §7: account, edge cross-check, Kiln's unkeyed mark on template-keyed rows, a generated matrix, and a census on every pin move. |
| 7 Kiln requests | §8: four new, four existing re-ranked. |

## 1. What Kiln records (main `444a6c6db`; read, not run)

- `alias_template_type` records a `SubstDelegation { kind: Alias, template, args: canonical, extra: 0 }` on the active recording key scope, and opens an `Alias` key scope when the delegation is not already linked. Rows resolved inside go to the alias key's buffer (the innermost frame that owns a scope) and to `specs()` under `spec=<the alias template>`. They do not go to the delegating key.
- A nested alias (`AOuter<T> = A1<T>`) delegates from the alias key's own scope: golden `subst-account-delegations.refs` has `key=alias:AOuter<S> rows=0` with root `A1<S>` and `key=alias:A1<S> rows=1`. Delegation is a graph.
- With no recording scope active (`R<n1::A> a;` at namespace scope, or inside a real instantiation), there is no delegation and no key. The row is `spec=R`, "one row per distinct resolution" (§18.9.2). This is `move_plain`.
- Default template arguments and constraints are keyed the same way: by the template. `DefaultArg` keys arrive with WP-4465, delegated only. `Satisfaction` keys do not exist on main; a delegated satisfaction is `unaccounted`.
- Read API Slip needs, all present: `subst_delegations(K)`, `subst_key_of(kind, template, args, extra)`, `is_delegation_trivial(ast, d)`, `SubstKey::unaccounted()`, `subst_root(K)` (an `Alias` key: one `Type` slot; a `DefaultArg` key at WP-4465: one `Args` slot).

## 2. The invariant

For every committed key `K` of a kind Slip reads:

- **I-whole.** `K.unaccounted() == Some(0)`, or `K`'s unit is indeterminate (`substitution/unaccounted`).
- **I-names, I-selections.** As design 267r §2: every row written in Kiln's order, every expression of the root walked.
- **I-edges.** Every `SubstDelegation` of `K` is written as an edge: to a committed key by identity, as linked-trivial, or the unit is indeterminate (`substitution/delegation-unlinked`).
- **I-kinds.** A committed key of a kind with no reader makes the translation unit indeterminate (`substitution/kind`).

"Every binding a keyed substitution makes is compared per key, or a unit refuses with a named cause" then holds by this argument: a binding is a row or a root expression of some key (I-names, I-selections); or it is in a sub-substitution, which is a delegation (I-edges) to a key with its own unit, to a kind not read (I-kinds), or to nothing, which Kiln counts (I-whole); or Kiln has no record of it, which is Kiln's account to report (I-whole) and Kiln's defect when it does not.

I-whole does not reach a substitution with no key. That is §5.

**A unit does not inherit its targets' causes.** A target with `unaccounted=?` (Kiln WP-4476) has its own unit, which refuses. An indeterminate unit on either side is a `derived_indeterminate` finding whichever unit names it (`slip_verify` `compare_derived`), so the observer is blocked without a transitive walk.

## 3. Changes to WP-267 (fix round 3)

Brief for the implementer. **Bug class: a binding in a keyed substitution that is compared as a set over the template's substitutions, or not compared.** Standing rules: no second reader; no fix-up infrastructure; Kiln is mutable, so a missing or wrong record is a Kiln request and never Slip code; every finding becomes a permanent non-`zz` test with clang-19-proved C++; your own variant probes are listed in the handback.

Round 3 is small and lands #114. The delegation reader is the follow-up package of §4, on the WP-291 pin.

### 3.1 Steps (on `wp/267-partial-match-units`, pin `07530ba1e`)

1. **Form B.** Merge `wp/267-form-b` (`86c036299`). `form` is 4. The frozen walk, `Slot::Names`, `names_unexplained`, `SUGAR_DEPTH` and ledger row 110 go. `substitution/unaccounted` is in force for `None` and for any count above 0. This closes N-2 and N-3 by deletion.
2. **WA-A, inside a match.** Land `swap_alias`, `move_alias` and the eight in-match siblings of §7.1 from `267r2-cxx/`. At this pin each must be **not Verified** on the wrong image, with `substitution/unaccounted` on the match's unit. Their controls (`*_ctl.cpp`, rule `m1` is `n1`) are indeterminate with the same cause; the test name says what flips them (`…_refused_until_alias_units`, `…_until_kiln_wp4465`, `…_until_kiln_wp3550`). A wrong image that verifies is a stop (§3.2).
3. **WA-A, outside a match.** Land `move_plain`, `swap_plain` and the eight plain siblings as pins of today's verdict, each named for what closes it (§7.1). Expected: the alias, default-argument and constraint forms verify (the limit); `move_plain_fn_template` and `move_plain_class_member` are rejected by the specialisation's own rows. Pin what the run gives and list it in the handback.
4. **MF-1.** Land `wa2_control_no_bound_type`, `wa2_control_no_bound_value`, and re-check 1's probes under their names without `zz_`: template name in qualifier, decltype in alias argument, enum in qualifier argument, using-declaration in a dependent base, qualified template name (as N-1 below), `nested_alias_underlying`. The three N-8 shapes assert the unit that rejects them. `sugar_depth_is_walk_depth` asserts `walk/depth`.
5. **Re-check 2's variants.** The 26 bodies of `review-probes/267r2` (`crates/slip_digest/tests/zz_review267r2/`) land without `zz_`. The six that head rejected only through an alias operand unit (`alias_default`, `alias_default_in_void_t`, `alias_default_nested`, `head_alias_value`, `head_alias_type`, `pack_in_alias_expansion`) are refused by the account at this pin; pin that.
6. **SF-1: say which section carries the rejection.** A substitution unit's trace must let a test say in which section two streams differ: `head` (k, form, outcome, deduced), `slots`, `rows`. Give the traced stream a mark at the start of each section (trace only, not hashed; if `Mark` cannot hold a label that is not a node, `Trace` gains `sections: Vec<(&'static str, u64)>`). Every case of `subst_partial_match.rs` declares `carried: &[Section]`, and the harness asserts that the sections differing between the pre's trace and the wrong image's mapped trace are exactly that set, and that none differs on the control. `assert_row_count` stays and runs after the verdict assertions.
7. **SF-2: no narrowing.** `substitution/head-operand` stays as wide as it is. Deciding which expression forms can hold a selection is a statement about C++ that Slip must not make; the fix is the slot (KR-267r-2). The cost is 0 units on lib/Support. Land `head_literal_operand` as `head_literal_operand_verifies_once_kiln_kr267r2_lands` (wrong image not Verified, control indeterminate with `head-operand`) and `head_no_literal` as it is. Say so in §2.5 (text in §5).
8. **N-1.** Land the qualified-template-name shape as `qtn_refused_until_kiln_wp4470` (wrong image and control indeterminate, `substitution/row-miss`). Rename the limit `partial-match-macro-args-unrowed` to `partial-match-args-unrowed` (text in §5).
9. **N-4.** Correct the mutation table: `keys-off` in `parse.rs` is killed by `slip_kiln --test parse::wp267_module_image_without_keys_is_recorded`.
10. **N-5.** After step 1 the two clean-cache bypasses are gone if they served only the walk; if either still exists for the bound walk, add the test that kills its mutant. `Bound(Profile)` in a root: a test that reaches it, or the arm becomes `substitution/folded`. **The namespace-row filter becomes a refusal:** a keyed row whose entity is a namespace or a namespace alias is `what` 5, indeterminate (`substitution/row-namespace`), tested through the hook that commits a key. No dependent lookup names a namespace, so a silent skip hides a record nobody expected. `rows.namespace` is 0 on lib/Support (round 2's census: the roles sum to all 5,569 rows). `R-head-operand-alias-counts` is killed in §4, not here.
11. **N-6.** Say why `reach/expected.txt` changed its `pattern_copy_same_loc` exemplar in `7fe214dd1`, or restore it.
12. **N-7.** Add `rows_keep_their_order_image`: `PP<T, void_t<typename T::X, typename T::Y>>` with an image that exchanges what `X` and `Y` bind (two members, two rules), rejected, `carried: [rows]`. Body and clang proof added to `docs/design/notes/267r-cxx/` with `prove.py`.
13. **Spec and docs.** §5 "at round 3". `docs/wp/WP-267.md` "Fix round 3" with the handback.
14. **Census.** lib/Support, the round-2 command. Report units and translation units refused by `substitution/unaccounted`, by Kiln's reason (`unlinked_alias`, `unlinked_default`, other). Expected from round 2's B lane: 1,172 keys in 123 translation units. Report whether those 123 are the 123 of WP-291's sentinel.
15. **Mutants** of §7.3 by name, with SHA-256 before, mutated and restored, and for each the failing assertion's message (so a kill by a count is visible).

### 3.2 Stops

- An in-match fixture of step 2 whose wrong image verifies. Send the body and Kiln's `keys` dump to the coordinator: Kiln's account under-reports (critical).
- A test of design 267r §6 whose wrong image verifies once the walk is gone. Same route. Do not restore any part of the walk.
- A control that verified in form A and is now refused by the account, other than `r_designator`, `r_ttp_default_in_qualifier`, `n8_alias_underlying` and the shapes of steps 2 and 5. Report it; pin it only on the coordinator's word.

### 3.3 Order of landing

1. Round 3, an independent review, #114 merges.
2. WP-291 lands as ruled, with the sentinel as named limit `partial-match-delegations-unread`. At `444a6c6db` the in-match alias pins change cause from `substitution/unaccounted` to `substitution/kind`; WP-291 lists the flips.
3. The package of §4.
4. Pin moves as Kiln lands WP-4465, KR-267r2-1, KR-267r2-2 and WP-3550 stage 2 (§9).

## 4. The follow-up package: delegated keys (new WP, on main after WP-291)

Trusted base. Its pin is Kiln main at its start; if WP-4465 is on it, `DefaultArg` is read in this package, otherwise in the pin move that brings it.

### 4.1 The unit, for every kind read

```text
key    := kind substitution, parent Unit(key of K.template), name substitution(k), disc
k      := 1 PartialMatch | 3 DefaultArg | 4 Alias        (Kiln's kind numbers)
disc   := the digest of K.args as a specialisation's;
          a DefaultArg adds the parameter's position
stream := k: uv, form: uv 5, outcome: uv,
          deduced: list<ArgView>            (k = 1 only)
          slots: list<Slot>, rows: list<Row>, edges: list<Edge>
Slot   := 0 not reached | 1 failed | 2 list<Root>
          (an Args slot: its elements; a Type or Expr slot: one root)
Edge   := 1 key:      kind: uv, ref (the target's template), the target's disc
        | 2 trivial:  kind: uv, ref, and the parameter's position for a DefaultArg
        | 3 unlinked: kind: uv, ref; indeterminate (substitution/delegation-unlinked)
```

- **One writer.** `write_all` writes one unit per committed key of a read kind. `partial_match` becomes `keyed_unit`; the kind decides only `deduced`, the head-operand check (k = 1) and the report name (`bindings in the match of D for <args>`, `bindings in alias R for <args>`, `bindings in the default argument <i> of D for <args>`). No unit is written from a delegation: the edge names the key, the loop over keys writes it. That is "no double write" by construction (Kiln: one identity, one key).
- **Edges.** For each record of `subst_delegations(K)`: `subst_key_of(kind, template, args, extra)` gives tag 1; else `is_delegation_trivial` gives tag 2; else tag 3. Each edge is encoded to a scratch stream, the encodings are sorted bytewise and deduplicated, then written (causes absorbed). Sorted, because Kiln's spec does not state an order for delegations and the set is all the unit needs: where a binding sits is in the root and the rows. References are mapped, so both images sort alike.
- **Rows** are the target's own, in its own coordinates: `entry` is numbered within the alias unit, no position is written, nothing is read from source. Requirement 5 of the implementer's list holds without further code.
- **Slots by tag, not by kind.** `Args`, `Type` and `Expr` are read for what they hold in a key of any kind; an unknown tag is `substitution/root-tag`.
- **Per-unit causes, every kind:** `unaccounted`, `row-miss` (a `SpecMiss` whose `spec` is `K.template`), `row-unresolved`, `row-namespace`, `folded`, `delegation-unlinked`, `root-tag`, `root-argument`, `pack-root`. `head-operand` is `PartialMatch`'s only, and an alias template-id in a head non-type parameter type still does not count for it: its expressions are in the `Alias` key's root, which is now read.
- **Sentinel.** `substitution/kind` fires for a committed key of `Satisfaction`, of an unknown kind, and of `DefaultArg` until this code reads it on real keys.
- **Cross-check.** A unit with a tag-3 edge and `unaccounted() == Some(0)`, or the reverse (no tag-3 edge, `subst_misses` 0, no `subst_reach_short`, and a count above 0 that Kiln's census attributes to a delegation), is counted in `digest.substitution.account_disagree`. Both records are Kiln's; a disagreement is a Kiln defect and the unit is indeterminate either way.

### 4.2 The implementer's five requirements

| # | Requirement | Ruling |
|---|---|---|
| 1 | Follow `subst_delegations` by recorded identity | **Accepted**, as edges. "Follow" means name the target; the target's unit is written by the loop over keys. |
| 2 | Compare delegated Alias Type selections and rows in the alias's coordinates | **Accepted**, in the alias key's own unit. **Amended:** not inlined into the delegating unit; inlining writes a shared key once per user and makes the shared content differ twice. |
| 3 | `linked-trivial` counts as covered | **Accepted**, on Kiln's predicate only (`is_delegation_trivial`), written as its own edge tag so that trivial against keyed is a difference. Slip keeps no list of names (`void_t`). |
| 4 | Refuse unread, missing or unknown keys | **Accepted and widened:** unread kind → sentinel; missing key → tag 3; and the account clause (I-whole), which is the part form A lacked. |
| 5 | Shared alias keys without duplicate writes and without source re-derivation | **Accepted**, by construction. |

### 4.3 Stops

- A relocation control of §7.1 that does not verify at a pin where its keys are whole. Send both mapped traces. Suspects in order: an alias root that keeps the spelling of the first use's arguments (KR-267r2-4), a delegation recorded on one image only, a row order that is not a function of the pattern and arguments.
- An `Alias` key whose rows differ between two parses of the same text with the uses in a different order (against §18.14.3 "first completed run"). To kiln-helper.
- CPU or peak memory of `subst_partial_match`, `head_coverage` or the lib/Support run above 1.5× main: report before merging.

## 5. Spec changes (`spec/digest.md`)

`86c036299`'s edits stand (form 4, "The key's account", the limit and the counter removed). On top of them:

### At round 3

**§2.4, replace the two limit bullets under "Coverage of substituted head entities" with:**

> - `spec-rows-set-semantics`: Kiln keys three substitutions by the template and not by the arguments (Kiln `spec/ast.md` §18.9.2): an alias template's type-id, a default template argument, and a constraint. Their `specs()` rows are compared as a set over the template's substitutions, so an image that changes which substitution resolves to which entity, leaving the set equal, verifies. One class moved between two namespaces that each declare the function an alias finds by argument-dependent lookup is enough (`move_plain`). Inside a partial-specialisation match the limit does not apply: the match's key is not whole and its unit refuses (§2.5). Outside one it is closed kind by kind as Kiln commits a key per substitution: alias templates (KR-267r2-1), default template arguments (KR-267r2-2), constraints (Kiln WP-3550). Pinned by `subst_keyed::move_plain_verifies_until_kiln_alias_keys_everywhere`, `…move_default_plain_verifies_until_kiln_default_keys_everywhere`, `…move_concept_plain_verifies_until_kiln_wp3550` and `head_coverage::lset_swap_pin_verifies_until_alias_keys`.
> - `partial-match-args-unrowed`: a dependent name in a partial's written argument list for which Kiln notes a miss instead of a keyed row: one written through a macro (Kiln WP-4456), a qualified template name in a dependent qualifier (Kiln WP-4470). Its substitution unit refuses through `substitution/row-miss`, including a binding-preserving relocation. The tests named `verifies_once_kiln_wp4456_lands` and `qtn_refused_until_kiln_wp4470` pin that refusal.

**§2.5, replace "The key's account" with:**

> **The key's account.** Kiln states for each committed key whether its rows and its recorded delegations are everything the substitution bound (`SubstKey::unaccounted()`, Kiln §18.14.11). Only a present zero says so. A positive count or an absent account makes the unit indeterminate (`substitution/unaccounted`). The count includes a sub-substitution Kiln delegated and has no key for: an alias template's type-id, a default template argument, a constraint. So a match that binds a name through one of those is refused, not read as a match that bound nothing. A `SpecMiss` for the key's template still gives `substitution/row-miss`.

**§2.5 "Rows", replace the sentence "A row whose entity is a namespace … which the partial specialisation's unit holds." with:**

> A row whose entity is a namespace or a namespace alias is `what` 5 and makes the unit indeterminate (`substitution/row-namespace`): a dependent lookup names no namespace, so the record is not one this unit knows how to read.

and add `| 5   indeterminate (substitution/row-namespace)` to `what`.

**§2.5 "What a root is read for", append:**

> `substitution/head-operand` is wider than the bindings it protects: a literal in such a type is an operand and refuses (`head_literal_operand_verifies_once_kiln_kr267r2_lands`). Slip does not decide which expressions can hold a selection.

**§2.5 "Limits", add:**

> - `partial-match-delegations-unkeyed`: a match that delegates to an alias template, a default template argument or a constraint for which Kiln commits no key is refused (`substitution/unaccounted`), a binding-preserving relocation included. Closed per kind by Kiln WP-4432 with the `Alias` units below, Kiln WP-4465 with the `DefaultArg` units, Kiln WP-3550 for constraints.

**§12:** remove `rows.namespace`; add `digest.substitution.unaccounted.none` (units refused for an absent account).

### At the follow-up package

**§2.5 "The unit", replace the first sentence through "`substitution(1)`" with:**

> **The unit.** One derived unit per committed key of a kind the walk reads: `PartialMatch` (1), `DefaultArg` (3) and `Alias` (4), Kiln's numbers. Kind `substitution`, parent the unit of the key's template (the partial specialisation, the template whose parameter has the default, the alias template; its first declaration), name `substitution(k)`, `disc` the key's canonical arguments written as a specialisation's, and for a `DefaultArg` then the parameter's position.

**Replace the grammar's first three lines with §4.1's `stream`, `Slot` and `Edge`, and add after "Rows":**

> **Edges.** A substitution delegates the parts of its pattern that are substitutions of another template without a specialisation of their own; Kiln records each (`subst_delegations`, Kiln §18.14.11). The unit writes one edge per distinct delegation, sorted by its bytes: to the committed key of that identity, named as that key's unit is named (tag 1); to a target Kiln proves binds nothing (`is_delegation_trivial`, tag 2); or to nothing, which makes the unit indeterminate (`substitution/delegation-unlinked`, tag 3). The target's rows and root are in the target's unit and nowhere else, so every user of one alias specialisation names one unit, and what the alias bound for `<n1::A>` is compared with what it bound for the arguments a rule maps to `<n1::A>`, never with the set over all its uses. A unit does not take its targets' causes: an indeterminate target is a finding of its own.

**"What fails closed", the `kind` row becomes:**

> | a committed key of a kind the walk does not read (`Satisfaction`, or one Kiln adds) | `substitution/kind` | kind |

and the paragraph "The `kind` sentinel is stricter than WP-153 §6.3 …" through "… on the corpus." is replaced by:

> A pin move that makes Kiln commit a kind the walk does not read fails closed every translation unit that holds such a key. It checks first: `digest.substitution.unread.*` on the corpus, and the per-case key counts of `subst_keyed.rs`.

**§2.5 "Limits":** strike `Alias` (and `DefaultArg` when read) from `partial-match-delegations-unkeyed`. **§2.4:** in the site-9 paragraph, after "their rows are entries of its unit", add "(and, for a substitution Kiln keys, of that key's substitution unit, §2.5)". **§11:** the scheme moves, since every substitution unit's stream changes; the coordinator rules the number. **§12:** `digest.substitution.edges`, `.edges.key.<kind>`, `.edges.trivial.<kind>`, `.edges.unlinked.<kind>`, `.account_disagree`, and `digest.operands.spec_rows.template_keyed.<alias|default_arg|constraint>` (§7.2).

## 6. Re-check 2's findings under this design

| Finding | Ruling |
|---|---|
| WA-A | In a match: refused at round 3 (account), compared at §4 (`Alias` unit). Plain: Kiln KR-267r2-1, then the same unit. |
| MF-1 | Round 3 step 4. |
| SF-1 | Round 3 step 6. With the walk gone a row-carried case has no second carrier; the section assertion shows it by trace, and `R-rows-counted-not-hashed` must fail every case declared `[rows]` on that assertion. |
| SF-2 | Rejected as proposed (step 7). The guard is wide on purpose; KR-267r-2 removes it. |
| N-1 | Step 8; limit renamed. Re-check 2's wish for misses keyed by `SubstKeyId` is met by the account (`subst_misses(K)` is part of `unaccounted`). |
| N-2, N-3 | Closed by deleting the walk and row 110. |
| N-4 | Step 9. |
| N-5 | Step 10; `R-head-operand-alias-counts` in §4 (`head_alias_value`'s control must verify there). |
| N-6, N-7 | Steps 11, 12. |

## 7. Tests

### 7.1 Fixtures (`267r2-cxx/`, generated and proved by `267r2-cxx/prove.py`; each has `_pre`, `_post`, `_ctl`)

`post`: class `A` is declared in `n2`, not `n1` (rule: `n2::A` is `n1::A`); `n1::D` and `n2::C` stay. `ctl`: `n1` renamed `m1` (rule: `m1` is `n1`). Swap cases exchange `A` and `B`. New test file `crates/slip_digest/tests/subst_keyed.rs`, bodies copied to `crates/slip_digest/tests/subst_keyed/`; `prove.py` and `proofs.txt` to `docs/design/notes/267r2-cxx/`.

| Fixture | Shape | Round 3 (`07530ba1e`) | §4 (`444a6c6db`) | Final, and what brings it |
|---|---|---|---|---|
| `swap_alias`, `move_alias` | `PP<T, void_t<R<T>>>` | refused, `unaccounted` | Mismatch, `Alias` unit, `carried: [slots, rows]`; ctl verifies | — |
| `move_alias_nested` | `R2<T> = R<T>` in the partial | refused | Mismatch on `R`'s unit; `R2`'s unit has a tag-1 edge and no row | — |
| `move_alias_shared` | two partials use `R<T>` | refused | Mismatch; exactly one unit for `R<n1::A>`; both match units hold the same edge | — |
| `move_alias_head_nttp` | `R<T> *P` in the partial's head | refused | Mismatch; no `head-operand`; ctl verifies | — |
| `move_member_alias` | `Tr<int>::Q<T>` | refused | Mismatch; the unit's parent is the member alias of `Tr<int>` | — |
| `move_alias_pack` | `RP<Ts...>` | refused | Mismatch | — |
| `move_default_in_match` | `void_t<typename DD<T>::type>`, `DD`'s default binds | refused | refused, `unaccounted` | Mismatch, `DefaultArg` unit: WP-4465 pin |
| `move_alias_default_in_match` | alias with a binding default | refused | refused | Mismatch: WP-4465 pin |
| `move_concept_in_match`, `move_requires_in_match` (C++20) | constrained partial | refused | refused | Mismatch: WP-3550 stage 2 |
| `move_plain`, `swap_plain`, `move_plain_alias_of_alias`, `move_plain_member_alias` | alias, no partial | **verifies (limit, pinned)** | same | Mismatch: KR-267r2-1 |
| `move_default_plain`, `swap_default_plain`, `move_var_default_plain` | default argument, no partial | pinned as run (expected: verifies) | same | Mismatch: KR-267r2-2 |
| `move_concept_plain`, `move_requires_fn_plain` (C++20) | constraint, no partial | pinned as run (expected: verifies) | same | Mismatch: WP-3550 stage 2 |
| `move_plain_fn_template`, `move_plain_class_member` | alias inside a real instantiation | pinned as run (expected: Mismatch by the specialisation's rows; if it verifies it joins the row above and KR-267r2-1's repros) | same | — |

Also permanent (round 3 steps 4, 5, 7, 8, 12): the MF-1 list, the 26 bodies of `review-probes/267r2`, `rows_keep_their_order_image`. At §4, re-pin the six alias-carried r2 bodies: `head_alias_value`, `head_alias_type`, `pack_in_alias_expansion` Mismatch by an `Alias` unit with controls verifying; the three `alias_default*` at the WP-4465 pin.

`spec-rows-set-semantics` closes for alias templates with **`move_plain`** (and its three siblings) going from Verified to Mismatch with a `derived_changed` on `bindings in alias R for <n1::A>`.

### 7.2 Hook and invariant tests

| Test | Asserts |
|---|---|
| `fail_closed_unaccounted_none`, `_positive` (exist in B) | each cause; `Some(0)` passes |
| `fail_closed_row_namespace` | a committed key with a row naming a namespace: `substitution/row-namespace` |
| `edge_unlinked_refuses` (§4) | a delegation with no key and a non-trivial region: tag 3, `delegation-unlinked`, also when the account is forced to 0 (`account_disagree` is 1) |
| `edge_trivial_is_not_a_key` (§4) | `void_t<typename T::X>`: one tag-2 edge, no `Alias` unit, verifies on the control |
| `edge_set_is_order_free` (§4) | a pattern that names two aliases in both orders: the same edge bytes |
| `alias_unit_written_once` (§4) | `move_alias_shared`: `units.alias` equals the number of committed `Alias` keys |
| `alias_target_no_account_refuses` (§4) | through the hook: a linked target with an absent account; the target's unit is indeterminate, the delegator's is not, the pair is not Verified (WP-4476's shape) |
| `kind_sentinel_unread_only` (§4) | a `Satisfaction` key through the hook: sentinel; an `Alias` key: none |
| `keyed_matrix` (§4; generated, as `every_position_binds`) | fillers {`typename T::X`, `T::template Z<int>`, `T::k`, ADL call `f(mk<T>())`} × carriers {direct, alias type-id, alias of alias, member alias of a class template, default template argument, alias default, requires-clause, concept} × sites {partial argument, partial head parameter type, plain use, function template body, class template member}. For each product clang accepts: the wrong image is Mismatch or indeterminate with a named cause, and the table of which is committed (`subst_keyed/matrix.expected`). A cell that verifies must be on the named-limit list of §5 or the test fails. A new carrier or site is one line. |
| harness, every case | per-case counts of keys by kind against the front end's own (`Table`), replacing `other_keys == 0`; `account_disagree` absent |

### 7.3 Mutants that must die

| Mutant | Where | Killed by (assertion) |
|---|---|---|
| `R-rows-counted-not-hashed` (re-check 2's) | `subst.rs` | every case declared `carried: [rows]` or `[slots, rows]`, on the section assertion |
| `root-not-written` | `subst.rs` | every case declared with `slots`, on the section assertion |
| `unaccounted-ignored`, `None-as-accounted` | `subst.rs` | round 3: `swap_alias`, `move_alias` (verdict), `fail_closed_unaccounted_*` |
| `row-namespace-skipped` | `subst.rs` | `fail_closed_row_namespace` |
| `alias-unit-not-written` | `subst.rs` (§4) | `move_alias`, `swap_alias` (verdict) |
| `alias-rows-and-root-inlined-in-delegator` | `subst.rs` (§4) | `alias_unit_written_once`, `move_alias_shared` (two findings where one is specified) |
| `edges-not-written` | `subst.rs` (§4) | `move_alias_nested` (the `R2` unit's edge), `edge_trivial_is_not_a_key` |
| `edge-unlinked-read-as-trivial` | `subst.rs` (§4) | `edge_unlinked_refuses` |
| `edges-in-kiln-order` | `subst.rs` (§4) | `edge_set_is_order_free` |
| `alias-kind-left-in-sentinel` | `subst.rs` (§4) | `kind_sentinel_unread_only`, every §4 control |
| `sentinel-dropped-for-satisfaction` | `subst.rs` (§4) | `kind_sentinel_unread_only` |
| `disc-without-default-parameter` | `subst.rs` (DefaultArg) | a template with two defaulted parameters, both binding: two units |
| `R-head-operand-alias-counts` (re-check 2's) | `operands.rs` | `head_alias_value`'s control verifies (§4) |
| round 2's 23 | as round 2 | as round 2, re-run; `names-*` and `sugar-*` retire with the walk |

## 8. The completeness check (finding the next missing delegation before a reviewer)

Four records, each Kiln's, each a counter and a cause:

1. **The account** (`unaccounted`, by Kiln's reason). A sub-substitution with a delegation record and no key shows here.
2. **The edge cross-check** (`account_disagree`). Slip's reading of the delegation records against Kiln's count.
3. **Kiln's unkeyed mark on template-keyed rows** (KR-267r2-1 item c). A `specs()` row keyed by a template that was recorded with no key scope owning the lookup is exactly a binding under set semantics. Until the mark exists the census is the plain count of `specs()` rows by the kind of their `spec` (`digest.operands.spec_rows.template_keyed.*`: no derivation, an upper bound). When a kind is keyed everywhere, the mark on a row of that kind becomes a cause (`kiln/spec-row-unkeyed`, on the unit that holds the row), in the pin-move package. From then a new sub-substitution site Kiln forgets to key fails closed on real code the day it lands.
4. **`substitution/kind`.** A kind Kiln starts to commit.

And two procedures:

- **The matrix** (`keyed_matrix`): carriers × sites × fillers, clang-proved, with the committed table of verdicts. The class was open because each round tested the carrier someone thought of.
- **The census run**, on every pin move and after every migration-path merge: lib/Support (C++17) and the libc++ and libstdc++ header sets at C++20 and C++23. Table: keys and units by kind, edges by tag and kind, units refused by cause, `account_disagree`, template-keyed rows by kind, translation units blocked by each cause. A number that is not 0 and not on §5's limit list goes to kiln-helper the same day with a reduced body. Kiln's own `cargo xtask written-refs census` is asked to carry the same three numbers (KR-267r2-1 item d), so the two suites can be compared.

What this does not catch: a substitution Kiln performs with no row, no delegation record and no region entry. That is Kiln's conformance (the Nope twins, the differential verifier), as design 231r's trust boundary says.

## 9. Kiln requests

Filed 2026-12-05 01:35 ET (kiln-helper): KR-267r2-1 (a, b, d, e) = Kiln WP-4479, its (c) closing mark = WP-4480 (together, starting first after WP-4465), KR-267r2-2 = WP-4481, KR-267r2-4 = WP-4482, KR-267r2-3 = WP-4483 (split from WP-3550), KR-267r-2 = WP-4246.

kiln-helper cannot read Slip's repository; the coordinator pastes the bodies. Dump command: `-std=c++17 -fkiln-dump-written-refs -fkiln-written-ref-keys` (`c++20` for the concept bodies). I checked Kiln main `444a6c6db` and `ext/wp-4465` first: none of the four new items is there (`need_alias_key` requires an active recording scope; WP-4465's `DefaultArg` row reads "when an active key delegates").

### KR-267r2-1 (critical: a wrong image verifies on Slip main in the operator's use case): an `Alias` key for every completed concrete alias substitution

```cpp
struct Base0 {};
template <class T> T mk();
namespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }
namespace n2 { struct C : Base0 {}; int f(Base0); }
template <class T> using R = decltype(f(mk<T>()));
R<n1::A> a; R<n1::D> d; R<n2::C> c;
```

Today (read): `'f' -> n1::f spec=R` and `'f' -> n2::f spec=R`, no `keys` line. Move `A` into `n2`: the same two rows. clang 19 proves the meaning changed (`267r2-cxx/move_plain_*.cpp` with `-DPROOF`).

Want:
- (a) `alias_template_type` opens and commits an `Alias` key whenever the arguments are not dependent and the alias is not linked-trivial, with or without an active recording scope. Expected dump: `key=alias:R@5:25<n1::A> rows=1`, `<n1::D> rows=1`, `<n2::C> rows=1`, each with its `Type` root and `unaccounted=0`. `specs()` unchanged (§18.14.8).
- (b) The contract sentence in §18.14.1: "every completed substitution of a non-trivial alias template's type-id with concrete arguments has a committed `Alias` key", including a first use under a suspended or trial scope whose result is cached (`alias_cache`), a member alias template of a class template specialisation (`267r2-cxx/move_plain_member_alias`), an alias reached from a real instantiation (`267r2-cxx/move_plain_fn_template`, `move_plain_class_member`), and an alias of an alias (`267r2-cxx/move_plain_alias_of_alias`).
- (c) **Design part: the closing mark.** A way to read that a `specs()` row keyed by a template (the alias, default-argument and constraint cases of §18.9.2) was recorded at least once with no key scope taking the lookup: a flag on the row, or a count per template. Kiln chooses the form. Rule: over-reporting is fine, under-reporting is a defect. With (a) in place the mark is never set for an alias template; Slip fails closed on it.
- (d) The census (`cargo xtask written-refs census`) reports, per kind, template-keyed rows with the mark, and the differential verifier checks (b).
- (e) Cost on `<bits/stdc++.h>` and libc++: keys, rows, bytes, time. Slip writes one unit per key, so the key count is Slip's cost too.

### KR-267r2-2 (critical, after 1): the same for default template arguments

```cpp
struct Base0 {};
template <class T> T mk();
namespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }
namespace n2 { struct C : Base0 {}; int f(Base0); }
template <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n1::A> a; DD<n1::D> d; DD<n2::C> c;
```

`DD<n1::A, int>` has the same arguments before and after `A` moves; the default's `f` row is `spec=DD`. Want: WP-4465's `DefaultArg` key at every completed substitution of a non-trivial dependent default with concrete prior arguments (class, variable and alias templates; `267r2-cxx/move_default_plain`, `move_var_default_plain`, `swap_default_plain`), and the mark of 1(c) for the kind. A function template's default is already re-keyed to the specialisation and needs nothing.

### KR-267r2-3 (raise WP-3550 stage 2): `Satisfaction` keys, delegated and plain

```cpp
// as above, then, -std=c++20:
template <class T> concept CF = requires { f(mk<T>()); };
template <CF T> struct W {};
W<n1::A> a; W<n1::D> d; W<n2::C> c;
```

Bodies: `267r2-cxx/move_concept_plain`, `move_requires_fn_plain`, `move_concept_in_match`, `move_requires_in_match`. Until it lands, Slip refuses every match that delegates a satisfaction (libstdc++'s 189 keys at C++20) and carries the plain form as a named limit. This is the libc++ target's blocker, not lib/Support's (C++17).

### KR-267r2-4 (spec, small, with one question)

In §18.14.11, state: (i) whether `subst_delegations(K)` has an order a reader may rely on, and whether one identity can appear twice (Slip sorts and deduplicates meanwhile); (ii) that an `Alias` key's root is built from the canonical arguments in every `clang_compat` mode. `alias_template_type` substitutes the sugared arguments from compat 22 and caches per written list, while the key's identity is the canonical list: if the root then keeps the first use's spelling, a root differs between two images that spell a use differently, and Slip's relocation controls fail.

### Existing, re-ranked

1. **WP-4465** (approved): land. It ends the last account refusals on lib/Support (`ErrorHandlerTraits`, 98 keys).
2. **WP-4476**: a linked target with `unaccounted=?`. Slip refuses on the target's own unit, so this is reach, not soundness.
3. **WP-4470** (qualified template name in a dependent qualifier), **WP-4456** (macro-written partial arguments): reach.
4. **KR-267r-2** (a root slot for head non-type parameter types): removes `head-operand`; 0 units on lib/Support.

## 10. Effect on WP-231, WP-291 and Form B

- **Form B** is the design from round 3 on. Form A ends. The criterion of 267r §7.3 item 4 ("every control unchanged") is replaced: a control the account refuses is a named fail-closed limit with a pin that names the Kiln work, as the WP-4456 controls already are. What ships before WP-4465: B, refusing 1,172 keys in 123 lib/Support translation units at `07530ba1e` (round 2's B lane), then the delegating-default keys only (104 at the old pin's count) once §4 reads `Alias`, then 0.
- **WP-291** lands after #114 as ruled, unchanged in scope. Its sentinel refuses the translation units that hold an `Alias` key (228 keys, 123 units); the round-3 census says whether those are the units the account already refused at the old pin, which I expect and did not measure. The sentinel's `Alias` arm is removed by §4, its `DefaultArg` arm at the WP-4465 pin, and what remains (`Satisfaction`, unknown) costs 0 on lib/Support and is permanent. WP-291's pin log line "A design addendum to 267r will define …" points here.
- **WP-231 / design 231r.** Nothing in WP-231's code changes. Its template-keyed site-9 rows stay (once every substitution has a key they are implied by the per-key units, and they cost nothing). 231r §3.4's prediction is confirmed as WA-A; its closing request KR-F is now KR-267r2-1 to -3, split by kind and ranked. `head_coverage::lset_swap_pin_verifies_until_alias_keys` flips at the KR-267r2-1 pin move with `move_plain`.
- **Design 267r.** §4 (form A, the frozen walk) and §5's `names_unexplained` are withdrawn. Line 429 is wrong at every pin read so far (`rows.expanded` is 0) and is replaced by this note: inside a match an alias's bindings are in the alias key, not in expanded rows. §3.2's "`SUBST_EXPANDED` rows are written" stays true and is not what closes the class.
- **Pin moves after §4**, each a WP-233-style package whose diff is the pin, the flipped pins and the struck limit text: WP-4465 (`DefaultArg` read; `move_default_in_match`, `alias_default*`, `r_ttp_default_in_qualifier` flip); KR-267r2-1 (`move_plain` and siblings flip; `kiln/spec-row-unkeyed` becomes a cause for alias templates; measure units, CPU and peak memory against the 1.5× bound first); KR-267r2-2; WP-3550 stage 2 (the `Satisfaction` reader is a package of its own: its root and outcome are not designed here).
- **Relocate.** `substitution-rows-not-read-by-relocate` now covers `Alias` and `DefaultArg` keys too. A move that changes an alias's ADL result is planned as if nothing changed and then refused by verify: a refusal, not a wrong answer.

## 11. What was not read or run

- No Slip and no Kiln binary. Every verdict in §7.1's table is a prediction from the records; the implementer pins what runs and stops per §3.2 and §4.3.
- That the plain default-argument and constraint forms verify on Slip is inferred from §18.9.2 and `spec/digest.md` §2.4, not run. The clang proofs show only that the meaning changes.
- Which key `move_plain_fn_template` and `move_plain_class_member` record under (the specialisation or the alias template) was not determined; the fixture decides.
- The translation-unit count of the remaining `unlinked_default` refusals after §4 and before WP-4465 is not known (98 of the 104 keys are `llvm::ErrorHandlerTraits`, from `Error.h`).
- The number of `Alias` keys an unconditional KR-267r2-1 commits per translation unit, and so its cost in Slip, is not known; KR-267r2-1 (e) and the pin move measure it.
- `86c036299` was read, not reviewed; round 3's independent review covers it.
