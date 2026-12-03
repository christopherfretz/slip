# Design 267r: a partial-specialisation match binds names by Kiln's rows and selections by Kiln's root

- Date: 2026-12-03 (16:31 ET)
- Revisits: WP-267 (WP-153 stage a), after re-check 1 (WA-2a, WA-2b; triggers (a) and (b))
- Supersedes: design 231r §3.2 ("roots yes, rows no") and WP-153's "never both for one key"
- Read: WP-267 head `1a8e9c947`; Slip main's `spec/digest.md`; Kiln `origin/main` `d3d1d6964` (batch 39 is on it: KR-A WP-4192, KR-B WP-4193, WP-4210, WP-4212)
- Run: clang++-19 only (`267r-cxx/prove.py`, 20 cases, `267r-cxx/proofs.txt`). No cargo, no Kiln binary. Every statement about what Kiln main records is from its spec, code and conformance goldens, and is marked "read, not run" where it matters.

## 0. The answer in one page

**Rows for names, the root for selections.** This is the division Kiln's own spec states (§18.14.10): "A key's rows say what each written name of the pattern bound to. A substitution also makes selections no written name has a row for: an operator's function, a constructor, a conversion. A root is a handle on what the key's substitution built."

WP-267 asked the root for both. A root answers the second question well: its expressions are built by the same builders as an instantiated body's, and the digest's ordinary expression walk reads them. It answers the first badly, for three reasons that no further fix round on the walk removes:

1. **Types are interned and canonical.** A name's binding survives in a root only as sugar, and only where Kiln's substituter happens to keep sugar. Slip then needs a list of every sugar position, which is what reopened twice.
2. **Some bindings are in no root slot at all.** Since Kiln WP-4210 the match also substitutes the partial's own non-type parameter types (`template <class T, void_t<typename T::X> *P> struct PP<T *, P>`). A root has one slot per written *argument*. `267r-cxx/r_head_nttp_type.cpp` and `267r-cxx/r_head_nttp_type_value.cpp` are clang-proved wrong images that no walk of the root can see. This is a third instance of the class, found by reading, before any reviewer.
3. **A walk has no second record to be checked against.** A missing sugar position is silent until someone writes the probe.

Rows have none of the three. A row is made where the substituter performs the lookup, whatever the syntax around the name. Kiln main's contract (§18.9.1 "Completeness", WP-4192) is that a covered recording site yields a row, a keyed row or a `SpecMiss`, and WP-4193 gave the partial's argument list its own occurrence scope, which was the reason design 231r rejected rows.

**What is still missing in Kiln** is the closing account: nothing compares a key's rows with the dependent names written in what the match substitutes. A lookup at a place with no recording site, or a keyed half dropped after its scope closed (§18.14.3 "Kept once"), is silent. That is request KR-267r-1. With it, "a missing row" is a Kiln defect that Kiln itself reports per key, and the unit fails closed on it.

**The invariant** (§2): for every committed `PartialMatch` key, the unit writes every keyed row, and the unit is indeterminate with a named cause unless Kiln says the key's names are all accounted for; every expression the root holds is walked, or the unit is indeterminate with a named cause.

**The interim** (§4): fix round 2 is built on the pin move to Kiln main and ships in **form A**: FR1's root walk frozen as it is (no position added), plus the rows. WA-2a, WA-2b and the head cases are closed by rows alone. The frozen `names` walk stays as a recorded workaround until KR-267r-1 lands, then **form B** deletes it. WP-267 does not merge at its FR1 head. No root fails closed on a template name or a bound: that guard would fail about two units in three (§4.3).

## 1. Roots against rows

### 1.1 What each record can and cannot say

| Question | Root (§18.14.10) | Rows (§18.14.2) |
|---|---|---|
| Which function did an operator, a constructor, a conversion, an implicit step select? | Yes: the built expression holds it, as in an instantiated body | Operators only (they have a token). Constructors and conversions have no entry |
| What did a written dependent name bind? | Only where sugar survives, and only for the written arguments | Yes, one row per lookup, wherever the name is written |
| A name in the partial's own non-type parameter type (WP-4210) | No slot | Yes (the scope is open during `check_deduced_partial_nttp_types`) |
| A name reached through an alias template the pattern keeps as its expansion | In the alias's underlying type, where the walk stops | Yes, flagged `SUBST_EXPANDED` |
| Two declarations of the same type (`using X = int` in two classes) | Only if the typedef sugar is kept on that path | Yes: `entity` is the declaration |
| Can completeness be checked mechanically? | No second record exists | Yes: the parser's entries against the substituter's rows (KR-267r-1) |

### 1.2 The list of positions is open

`267r-cxx/proofs.txt` proves 19 wrong images with clang 19 (pre and post compile, the partial stays selected, a `static_assert` in its body fires only on post). Nine are re-check 1's. Seven more are in positions neither round looked at, written in ten minutes from the grammar:

| File | Where the binding is |
|---|---|
| `r_head_nttp_type.cpp`, `r_head_nttp_type_value.cpp` | the partial's own non-type parameter type: **no root slot** |
| `r_ttp_default_in_qualifier.cpp` | a template template argument whose parameter has a default that uses it |
| `r_bound_in_function_type.cpp` | an array bound inside a parameter of a function type inside an alias argument |
| `r_noexcept_operand.cpp` | the `noexcept` operand of a function type |
| `r_designator.cpp` | an initializer of a designated-initializer list in a `decltype` |
| `r_alignof_in_bound.cpp` | `alignof` of a type in a bound of a type root |

I did not run Slip on them and do not claim which FR1 misses beyond the first two. The point is the first two: they cannot be fixed in the walk at all.

### 1.3 The operator's rules decide the rest

- **Kiln is mutable, fix at the source.** The fact wanted is "what did this lookup find". Kiln's substituter has it in hand at the lookup. The root walk reconstructs it afterwards from what the type system kept.
- **No fix-up infrastructure.** `Slot::Names` with `Walk::subst_names` is Slip code that re-derives what Kiln's rows state. Re-check 1 says so (FU-1). It is allowed to live only as a ledger-recorded workaround with a removal trigger (§4.2).
- **Slip does not emulate C++.** A complete walk would need the answer to "in which syntactic positions can a template argument hold a name", which is a statement of the C++ grammar. The rows need only "Kiln records each lookup it performs".

### 1.4 What rows need that they did not have on 2026-12-03 08:15

Design 231r §3.2 measured, on the old pin, keys committed with 0 rows and no miss (`tw1`, `tw3`, `pm1`, `pm2`, `ps_macro_twice`). On Kiln main:

- §18.14.3: "Class and variable partial specializations substitute their written argument list with an occurrence scope bounded by the template-id (WP-4193). The substitution consumes repeated occurrences of an interned dependent type in written order, including types written inside expression arguments. A spelling in the body, base list or requires-clause cannot supply an argument's row. ... a missing occurrence still yields the §18.9.1 miss when the match succeeds."
- Golden `tests/conformance/written_refs/subst-partial-type-occurrences.refs`: `PS<T, void_t<typename T::X>, void_t<typename T::X>>` has `rows=2`; three occurrences have 3; `sizeof(typename T::X)` beside `void_t<typename T::X>` has 2 in both orders.
- Golden `subst-partial-library-heads.refs`: libstdc++'s `__rebind`, `__iterator_traits`, `__is_invocable_impl`, `__duration_common_type` shapes all have their rows, including `'rebind'` as a qualifier component.
- `written_specs.rs` `partial_occurrence_miss`: a name the match resolved whose occurrence cannot be placed notes `SpecMiss { spec: the written partial, at: its location }` when the match completes.

So the 231r objection is answered at the source. What remains is §0's closing account.

## 2. The invariant

For a committed `PartialMatch` key `K` of partial specialisation `D`:

- **I-names.** Every row of `subst_rows(K)` is written into `K`'s substitution unit, in Kiln's order. The unit is indeterminate, with the cause named, when any of these holds:
  - Kiln lists an unaccounted entry for `K` (`substitution/unaccounted`; form B, KR-267r-1);
  - `spec_misses()` holds a miss whose `spec` is `D` (`substitution/row-miss`; both forms, on Kiln main today);
  - a row has no entity and is neither built-in nor still dependent (`substitution/row-unresolved`).
- **I-selections.** Every expression Layer S reaches in the root is walked as an operand: a `decltype` or `typeof` operand, an expression argument, a `noexcept` operand, and in a root also every bound (site 3). A slot whose expression Kiln did not keep (`Folded`, `Unkept`, `Splice`) makes the unit indeterminate (`substitution/folded` is the new cause; the other two have theirs).
- **I-head.** A partial whose own non-type parameter type holds an expression operand has no root slot for it: the unit is indeterminate (`substitution/head-operand`) until KR-267r-2.

"Every binding is written, or the unit fails closed with a named cause" is then true by a two-line argument: a binding is a name lookup (a row, or Kiln says the key is not whole) or a selection without a token (an expression node of the root, walked, or the slot says it was not kept).

What a test can enforce, and what detects a hole on real code, is §6.3 and §5.

## 3. The unit

### 3.1 Stream

```text
stream := k: uv 1, form: uv, outcome: uv, deduced: list<ArgView>,
          slots: list<Slot>, rows: list<Row>
form   := 3   form A: Root ends with `names` (the frozen FR1 walk)
        | 4   form B: Root has no `names`
Slot   := 0 not reached | 1 failed | 2 list<Root>
Root   := 1 expression: the expression as a child (§6), operands [, names]
        | 2 type: the type's digest, operands [, names]
        | 3 template: ArgView
        | 4 value: ArgView
        | 5 pack: indeterminate (substitution/pack-root)
operands := count, then each entry as an operand unit writes it (§2.4);
            in a root a bound is an entry of site 3
Row    := entry: uv     the row's pattern entry, numbered within the unit
                        from 0 in the order of each entry's first row
          role: uv      the entry's role (Kiln's `RefRole` number)
          flags: uv     bit 0 SUBST_EXPANDED, bit 1 REWRITTEN, bit 2 REVERSED
          what:  1, ref entity, found: (0 | 1, ref)
               | 2      a built-in operator (SPEC_BUILTIN)
               | 3      still dependent (SUBST_DEPENDENT)
               | 4      indeterminate (substitution/row-unresolved)
```

### 3.2 Decisions in it

- **Order, not a sorted set.** Kiln §18.14.4: `subst_rows(key)` "is in the order the key's own substitution reached the names ... The order depends on the key's pattern and arguments only". Writing rows in that order, with entries numbered by first appearance, names each entry without a source position and keeps apart two entries that exchange what they bind. Form T's (owner, region, ordinal) naming of WP-153 §3.5 is not needed.
- **`entity` and `found`.** Both, each as a `ref` (§4.1), so a rule maps them. `found` is the using-shadow or the template; FR1's `wa1_variant_using_declaration` depends on the shadow being written.
- **Not written:** `how`, `udir`, `adl`, `routes`, `naming_class`. A specialisation's own row at site 9 (§2.4) writes its entity only; this unit is its analogue and writes one field more. The route facts belong to relocate's planning, where the limit `substitution-rows-not-read-by-relocate` already stands.
- **A row whose entity is a namespace or a namespace alias is skipped** and counted (`digest.substitution.rows.namespace`). It is L1 of §2.4, and re-check 1 judged the exclusion sound for this unit.
- **`SUBST_EXPANDED` rows are written.** They are what the match bound through an alias template's type-id. This makes the unit see per key what the alias template's own `specs()` rows hold only as a set (231r §3.4, limit `spec-rows-set-semantics`).
- **A real instantiation the match triggers is not this unit's.** Kiln §18.14.3: a nested real instantiation "records in `specs()` under its own specialization and nothing in the enclosing key". `typename E3<T>::type` whose member typedef holds `typename U::X` is read by the units of `E3<n::S>` (note N-8).
- **The root keeps its two jobs:** the result (canonical types and values, slot by slot) and the selections (the expression walk). The digest reads a root exactly as it reads the written type of a declaration, with one difference: a declaration's names come from the ledger's main-table rows, a root's from the key's rows. The sentence in `operands/slots.rs` "except in a substitution unit's root, which has no rows" becomes false and goes with form B.
- **Bounds in a root are operands** (site 3). In ordinary code a constant bound's names are the ledger's and the site is reserved. In a root the bound's expression is what the substitution built, and a selection inside it (a conversion function in `char[1 + T()]`) has no token and no row. This is the fix for the expression half of WA-2b; the name half (`T::k`, `sizeof(typename T::X)`) is rows.
- **Template names are not touched in Layer S.** WA-2a's binding is a name (`Z`, role `template`, `PatternNode::Template`); its row carries it. `ArgView::Template` and `TemplateSpecialization.name` stay `Plain`.

### 3.3 Sentinels and causes

Unchanged from FR1: `off`, `prefix-keys`, `module-keys`, `module-keys-left-out`, `incomplete`, `kind`, `local`, `parent`, `root-tag`, `root-argument`, `pack-root`.

New, all `Unaccounted`, all per unit:

| Cause | When | Form |
|---|---|---|
| `substitution/row-miss` | `spec_misses()` holds a miss whose `spec` is the key's `template` | A and B |
| `substitution/row-unresolved` | a row with no entity, not `SPEC_BUILTIN`, not `SUBST_DEPENDENT` | A and B |
| `substitution/folded` | a `Slot::Folded` met in a root's walk | A and B |
| `substitution/head-operand` | a non-type parameter of `D` whose written type is instantiation-dependent and whose operand scan (`operands::of_type`) gives an entry | A and B, until KR-267r-2 |
| `substitution/unaccounted` | Kiln lists an unaccounted entry for the key | B |

`substitution/row-miss` is in addition to design 231r §4's miss conservation, which stays as it is: the miss is still consumed by `D`'s unit or swept to `<order>`. A miss keyed to a written partial whose keys are those of an instantiated member partial (Kiln's `written_partial_pattern`) names no key's `template`; it falls to the sweep, which is wider. Slip does not walk `instantiated_from` to narrow it.

`substitution/sugar-depth` (MF-3): unreachable, as re-check 1 found (`walk/depth` fires first). Form A keeps the branch and §2.5 says it is defensive; form B deletes it with the walk.

## 4. The interim

### 4.1 Order of work

1. **WP-231 merges first**, as its own merge list provides: named limit `partial-match-outcome-only`, tripwire pins. Nothing in it changes.
2. **WP-270** (pin to `7454308ac`) merges as reviewed.
3. **WP-271** moves the pin to Kiln main (at least `d3d1d6964`). It is already planned and batch 39 is on main. Its checklist gains: the keyed-row pins of `subst_partial_match.rs` do not exist on main yet, so nothing flips there; `k7_partial_pins_verify_until_kiln_wp4210` flips (Kiln now substitutes the head type).
4. **WP-267 fix round 2** branches from WP-271's head and builds form A (§7). It does not start on the old pin: there the rows are the ones 231r measured as incomplete.
5. **Kiln builds KR-267r-1 and KR-267r-2.** The pin move that carries KR-267r-1 is followed by a small package, form B: delete the walk, read the account (§7.3).

WP-267 does **not** merge at `1a8e9c947`. If WP-271 slips by more than a day the coordinator may merge FR1 with the nine WA-2 shapes pinned as tripwires under two named limits; I recommend against it, because the pin move is hours of mechanical work and FR1's walk is about to be frozen and then deleted.

### 4.2 Why form A keeps the frozen walk

Between the pin move and KR-267r-1, a lookup with no recording site gives no row and no miss. FR1's walk covers the shapes its 52 tests pin. Keeping it costs nothing in rejections (it adds content only) and means form A is never weaker than FR1 on any shape. It is a workaround and is recorded as one:

- `docs/requests/kiln-workarounds.md`, new row: defect "no per-key account of the names a `PartialMatch` substitutes (KR-267r-1)"; Slip location `operands/slots.rs` `Slot::Names`, `operands.rs` `consume`'s `Names` arm, `subst.rs` `begin_names`/`write_names`; removal: the pin move that carries KR-267r-1.
- **Frozen** means: fix round 2 adds no `Slot::Names`, reclassifies no `Plain`, and no review finding against form A is fixed in the walk. A wrong image that verifies in form A is, by construction, a lookup Kiln gave no row for: it goes to kiln-helper as a §18.9.1 defect with its repro, and lands as a test.

### 4.3 The guard the brief suggests, and its cost

"Fail closed on any root holding a template name or a bound", estimated from reading:

- **Template names.** `TemplateSpecialization.name` is on every template-id in sugar, so every root that is `void_t<…>`, `enable_if_t<…>`, `__void_t<…>` or holds one. WP-267's census: 42,530 units on 133 lib/Support TUs, 15,412 with no binding, so about 27,100 units (64%) have sugar that binds something, and nearly all of that sugar is a template-id. Design 231r §5.3 measured the equivalent guard at 130 of 142 TUs. Restricting it to `ArgView::Template` (template template arguments only) would be cheap, but then `typename T::template rebind<U>::other` (libstdc++ `__rebind`, 124 TUs in the KR-A census) is the same binding through the other arm.
- **Bounds.** Small but not zero: a partial with a written bound matches only an array type (`is_array<T[N]>`, `remove_extent`, `extent`, libc++ `__unique_if<_Tp[_Np]>`). I could not count it without a run.

Neither is needed. Rows close WA-2a at no cost in rejections, and writing a root's bound as an operand closes WA-2b's expression half the same way. **Rejected.**

### 4.4 What form A still cannot see

A name lookup that (i) Kiln gives no row and no miss, and (ii) FR1's walk does not read. On Kiln main (i) is a defect of a covered site. The census of §5 looks for it on real code; form B makes it a per-key refusal.

A selection without a token in the partial's own non-type parameter type: refused (`substitution/head-operand`).

## 5. The census: finding a missing row without a reviewer

Counters (`spec/digest.md` §12), all `digest.substitution.*`, each only when not 0:

| Counter | Counts | Form |
|---|---|---|
| `rows` | rows written | A, B |
| `rows.expanded`, `rows.dependent`, `rows.builtin`, `rows.namespace` | by `what` and flag | A, B |
| `rows.role.<role>` | rows by the entry's role | A, B |
| `row_miss` | units with `substitution/row-miss` | A, B |
| `head_operand`, `folded` | units with those causes | A, B |
| `names_unexplained` | names the frozen walk collected that no record explains (below) | A |
| `unaccounted` | units with `substitution/unaccounted` | B |

**`names_unexplained` (form A's self-check).** A declaration `d` in a root's `names` is *explained* when it is the `entity` or `found` of a row of the key, or the `entity` or `found` of a main-table entry that is not dependent and whose `enclosing` is `D` (a name the pattern itself resolved). Anything else is a binding the root shows and no row records: a candidate missing row. It is a counter, not a cause, because the walk has already written the name. It is asserted 0 on every case of `subst_partial_match.rs`, and it is reported on the lib/Support and libc++ censuses. A non-zero count is sampled (the unit's name and the declaration) and goes to kiln-helper, or shows the rule above is too narrow, which the handback says.

**Form B's self-check is Kiln's.** `unaccounted` is the count of keys Kiln itself says are not whole. KR-267r-1 also asks Kiln for the same census in its own suite (its conformance corpus, `<bits/stdc++.h>`, libc++), by role.

**The census run for fix round 2** (lib/Support, 151 observers, the WP-267 command; and the libc++ header set WP-231 uses): the table of WP-267's handback, plus every counter above, plus the per-cause TU counts. Expected: `names_unexplained` 0; `row_miss` equal to the KR-A/KR-B joint census (1 TU, `zip_shortest`, which is not a partial's miss, so 0 units); `head_operand` 0; `folded` 0; no new rejection against main.

## 6. Tests

All in `crates/slip_digest/tests/subst_partial_match.rs` unless said. Every case is the existing `case()` shape: the pre has its units and no fail-closed cause; the wrong image (`n::S::X` renamed to `h`, or `k` to `h7`) is rejected with a `DerivedChanged` on a substitution unit; the relocation control (`n` to `m`) verifies. Every body is in `267r-cxx/` and clang-19-proved (`267r-cxx/proofs.txt`).

### 6.1 Re-check 1's probes, permanent

| Test | Body (`267r-cxx/`) | Also asserts |
|---|---|---|
| `wa2a_ttp_in_typedef_qualifier` | `wa2a_ttp_in_typedef_qualifier.cpp` | a row of role `template` names `n::S::X::Z` |
| `wa2a_ttp_in_alias_argument` | `wa2a_ttp_in_alias_argument.cpp` | same |
| `wa2a_ttp_in_expression_root` | `wa2a_ttp_in_expression_root.cpp` | same |
| `wa2a_ttp_in_bound` | `wa2a_ttp_in_bound.cpp` | same |
| `wa2b_bound_sizeof_type` | `wa2b_bound_sizeof_type.cpp` | a row of role `type` names `n::S::X` |
| `wa2b_bound_in_type_root` | `wa2b_bound_in_type_root.cpp` | same |
| `wa2b_bound_qualifier_argument` | `wa2b_bound_qualifier_argument.cpp` | same |
| `wa2b_bound_variable_template` | `wa2b_bound_variable_template.cpp` | same |
| `wa2b_bound_value_binding` | `wa2b_bound_value_binding.cpp` | a row of role `expr` names `n::S::k` |
| `wa2_control_no_bound_type`, `wa2_control_no_bound_value` | re-check 1's two controls (`sizeof(W<F<typename T::X>::value>) * 0`, `sizeof(W<T::k>) * 0`) | rejected, as before |
| `mf2_second_name_differs` | `mf2_second_name_differs.cpp` | (MF-2) |
| `n8_alias_underlying` | `n8_alias_underlying.cpp` | (N-8) rejected; the rejecting units are pinned. Expected from Kiln §18.14.2: this unit, by a `SUBST_EXPANDED` row, and `A1`'s operand unit. If the pin gives only the second, pin that and say so in the handback: it is not a stop |
| `n8_member_typedef_underlying` | `n8_member_typedef_underlying.cpp` | (N-8) rejected by the units of `E3<n::S>`, not by this unit |
| `fail_closed_pack_root` | re-check 1's `zz_r1_q3_pack_root_fires` | (MF-3) cause `substitution/pack-root` |
| `fail_closed_local` | re-check 1's `zz_r1_q3_local_fires` | (MF-3) cause `substitution/local` |

The other probes of `review-probes/267r1` `zz_review-267r1.rs` (the ten that pass: controls and variants) land under their names without `zz_`. `zz_r1_q3_sugar_depth_fires` lands as `sugar_depth_is_walk_depth`, asserting `walk/depth`.

### 6.2 New in this design

| Test | Body | Asserts |
|---|---|---|
| `head_nttp_type` | `r_head_nttp_type.cpp` | wrong image rejected by the substitution unit; the changed binding is in a row and in no root slot |
| `head_nttp_type_value` | `r_head_nttp_type_value.cpp` | the unit is indeterminate, `substitution/head-operand` (the type is `decltype(T::k)`); flips to "rejected" with KR-267r-2 |
| `r_ttp_default_in_qualifier`, `r_bound_in_function_type`, `r_noexcept_operand`, `r_designator`, `r_alignof_in_bound` | the files of those names | rejected; control verifies |
| `rows_role_type`, `_nns`, `_template`, `_expr`, `_member`, `_operator` | one small body per role (`typename T::X`; `typename T::X::Y`; `T::template Z<int>`; `decltype(T::k)`; `decltype(T().m)`; `decltype(T() + T())`), each with a wrong image that changes only that entry's binding | the row's role and entity; `digest.substitution.rows.role.<role>` is 1 |
| `rows_keep_their_order` | `PP<T, void_t<typename T::X, typename T::Y>>`, and an image that exchanges what `X` and `Y` bind (two members, two rules) | rejected; a sorted-set writer would verify |
| `rows_found_shadow` | FR1's `wa1_variant_using_declaration` body | the row's `found` is the shadow; the image that binds through another using-declaration to the same type is rejected |
| `rows_expanded` | `n8_alias_underlying.cpp` | `digest.substitution.rows.expanded` is 1 (if the pin gives the row; see 6.1) |
| `rows_builtin_operator` | `PP<T, void_t<decltype(T::k + 1)>>` | a row `what` 2; equal on the control |
| `rows_still_dependent` | a generic lambda in the argument (`decltype([](auto a) { return a.m; })`, the shape of Kiln's `subst-partial-generic-lambda.cpp`) | a row `what` 3; no cause |
| `rows_empty_expansion` | `r_empty_expansion_not_reached.cpp` | the key for `L<>` has no row for `Ts::X` and no cause in form A; in form B Kiln's not-reached mark keeps it without cause (the test is the pin for KR-267r-1's design part) |
| `bound_selection_in_root` | `PP<T, void_t<char[1 + int(T())]>>` with `S::operator int` against `Base::operator int` (hide by a deleted-and-renamed member is not possible; the image moves the conversion function into `Base` and removes it from `S`) | the root's site-3 operand names the conversion function; rejected. clang proof to be added to `267r-cxx/` by the implementer with `prove.py` |
| `fail_closed_row_miss` | through the hooks FR1's sentinel tests use: note a `SpecMiss` whose `spec` is the partial | every unit of that partial is indeterminate, `substitution/row-miss`; another partial's unit is not |
| `fail_closed_row_unresolved` | through the hooks: commit a key with a row with no entity and no flag | `substitution/row-unresolved` |
| `fail_closed_folded` | `PP<T, void_t<_BitInt(sizeof(typename T::X) * 8)>>` or the vector-size form, whichever Kiln folds at the pin | `substitution/folded`, or, if Kiln keeps the width (`width_expr`), rejected through the bound |
| `names_unexplained_is_zero` | every case of the file (the shared harness asserts it) | the counter is absent |
| `fail_closed_unaccounted` (form B) | through the hooks: a key with an unaccounted entry | `substitution/unaccounted` |

The flips at the pin move, inside fix round 2: `probe_tw1_roots_not_rows`, `probe_tw3`, `probe_pm1`, `probe_pm2`, `ps_macro_twice`, `variant_written_three_times`, `variant_written_twice_one_argument` pinned 0 keyed rows; on Kiln main they have rows (golden `subst-partial-type-occurrences.refs`). Re-pin each to its count and rename `probe_tw1_roots_not_rows` to `probe_tw1`. A case that still has 0 rows and a binding is a Kiln defect and a stop (§7.2).

### 6.3 The tests that enforce the invariant

- **I-names, by mutation.** `rows-not-written` must fail exactly the nine `wa2*` tests, `head_nttp_type`, `rows_*` and whichever `r_*` the frozen walk does not read. That each of those is rejected *only* by rows is the proof that no walk patch crept in.
- **I-names, by construction.** The harness asserts, per case, `digest.substitution.rows` + `rows.namespace` = the sum of `subst_rows(k).len()` over the `PartialMatch` keys (read through `slip_kiln`'s table, as `Table` does today).
- **I-selections, at compile time.** In a root's walk, `consume`'s match on `Slot` has no arm that does nothing for a slot holding an expression. `Bound(ExprOperand::Expr)` pushes site 3, `Folded` sets the cause. The existing `slots_reaches_every_field` keeps every field of Kiln's type views in a slot.
- **The class as a property.** `subst_partial_match.rs` gains one table-driven test, `every_position_binds`: a list of argument templates with a hole (`typename FT<{}>::type`, `void_t<{}>`, `sizeof({}) * 0`, `char[sizeof({})]`, `void (*)({})`, `void (*)() noexcept(noexcept({}()))`, `decltype({}())`, `E<{}>`, `typename E<{}>::type`, `E<void, {}...>` and each nested once in each other) crossed with three fillers (`typename T::X`, `T::X::template Z` where a template is wanted, `T::k` where a value is). For each product that clang accepts in the fixture's check list, the wrong image must be rejected by the substitution unit or the unit must be indeterminate. A new position is one line in the table. The products are generated at test time from the two lists; the clang check of the generated set is `267r-cxx/prove.py`'s job (the implementer extends it with the same two lists and commits `proofs.txt`).

### 6.4 Mutants that must die

| Mutant | File | Killed by |
|---|---|---|
| `rows-not-written` | `subst.rs` | the nine `wa2*`, `head_nttp_type`, `rows_*` |
| `rows-first-only` | `subst.rs` | `rows_keep_their_order`, `wa2a_ttp_in_typedef_qualifier` (its rows are `X` then `Z`) |
| `rows-sorted` | `subst.rs` | `rows_keep_their_order` |
| `rows-found-dropped` | `subst.rs` | `rows_found_shadow` |
| `rows-expanded-skipped` | `subst.rs` | `rows_expanded` |
| `rows-entry-number-dropped` | `subst.rs` | `rows_keep_their_order` |
| `row-miss-ignored` | `subst.rs` | `fail_closed_row_miss` |
| `row-unresolved-read-as-dependent` | `subst.rs` | `fail_closed_row_unresolved` |
| `root-bound-not-walked` | `operands.rs` | `bound_selection_in_root` |
| `folded-ignored-in-root` | `operands.rs` | `fail_closed_folded` |
| `head-operand-ignored` | `subst.rs` | `head_nttp_type_value` |
| `names-first-only` (re-check 1's) | `operands.rs` | `mf2_second_name_differs` |
| `unaccounted-ignored` (form B) | `subst.rs` | `fail_closed_unaccounted` |
| FR1's seven | as FR1 | as FR1, except `rows-instead-of-roots`, which is retired: its replacement is `root-not-written`, killed by `variant_nttp_value`, `bound_selection_in_root` and FR1's operator and constructor fixtures |

`template-parm-not-named` (N-7) stays equivalent in form A: pin it with a comment at the `TemplateTypeParm` arm ("no root from concrete arguments holds an unsubstituted parameter; equivalent mutant, re-check 1 N-7"). It is deleted with the walk.

## 7. Changes to WP-267 (fix round 2)

Brief for the implementer. **Bug class: a binding the match depends on that the unit does not write.** Standing rules: no second reader; no fix-up infrastructure; Kiln is mutable, so a missing or wrong record is a Kiln request and never Slip code; every finding becomes a permanent non-`zz` test; your own variant probes are listed in the handback.

### 7.1 Form A, on WP-271's head (Kiln main)

1. Merge WP-271's head. Re-pin the keyed-row counts (§6.2's last paragraph).
2. `subst.rs`: after the slots, write `rows` as §3.1. Read `subst_rows(id)`; number entries by first row; skip and count namespace rows; write `entity` and `found` with `Walk::write_ref` on `Walk::entity` of each, as `write_names` writes a name today. `form` is 3.
3. `subst.rs`: `substitution/row-miss` (index `spec_misses()` by `spec` once per translation unit), `substitution/row-unresolved`, `substitution/head-operand` (for each non-type parameter of `D` whose type is instantiation-dependent, `operands::of_type`; any entry sets the cause; nothing of it is written).
4. `operands.rs` `consume`: in a root's walk (`Walk::subst_names.is_some()` today; give it a name of its own, `Walk::in_root`), `Slot::Bound(ExprOperand::Expr(e))` is `push(w, Op::Expr(BOUND, e), out, d)` with `BOUND` = 3, and `Slot::Folded` sets `substitution/folded`. Outside a root nothing changes. `spec/digest.md` §2.4's site table says so (§8).
5. `subst.rs` `root`: call `begin_names` before `w.write_type` for a type root (N-9).
6. The frozen walk: no other change to `slots.rs`. Add the ledger row of §4.2. Add the N-7 comment.
7. Counters of §5, with `names_unexplained`.
8. Tests of §6, the mutants of §6.4 by name with SHA-256 before and after.
9. `spec/digest.md` as §8; `docs/wp/WP-267.md` "Fix round 2".
10. The census of §5 and the p1 suite (`relocate_render_verify`): the 32 class-I pins must not move.
11. The merge list with WP-231 (which will have merged): items 1 to 6 of `docs/wp/WP-267.md` "Second merge with WP-231" are this round's to do. Item 6 changes: `k7_partial_pins_verify_until_kiln_wp4210` no longer verifies on this pin; it becomes `head_nttp_type` and its siblings.

### 7.2 Stops

- **A `wa2*`, `head_nttp_type` or `rows_role_*` test whose row is absent on the pin.** Do not touch the walk. Send the body and the keyed dump to the coordinator for kiln-helper (critical: a covered site of §18.9.1 with no row and no miss). The round waits for the fix and the pin move.
- **A relocation control that no longer verifies because of a row.** Send the two streams (`trace`) to the coordinator. The suspects, in order: a row whose `found` is a declaration relocate rewrites, a row order that is not a function of the pattern and arguments (a Kiln defect against §18.14.4), an `SUBST_EXPANDED` row that depends on which use came first (against §18.14.3 "first completed run").
- **`names_unexplained` not 0 on a test case.** Report the case; do not widen the rule to make it 0 without saying so.

### 7.3 Form B, after the pin move that carries KR-267r-1

A separate small package (it is deletion):

1. Delete `Slot::Names` (the five arms return to `Plain` / `Denotes` as before FR1), `Walk::subst_names`, `begin_names`, `write_names`, `SUGAR_DEPTH`, the clean-type cache bypass in `scan`, `names_unexplained`, the ledger row.
2. `form` 4. Read Kiln's account per key: any unaccounted entry is `substitution/unaccounted`. Kiln's not-reached mark is a row `what` 5 if Kiln makes it a row (KR-267r-1 leaves the representation to Kiln; §8 is amended in that package to match).
3. `substitution/row-miss` stays (a miss is still a miss).
4. FR1's WA-1 tests and every test of §6 must pass unchanged in outcome. That is the proof that rows carried the class alone. A test that now verifies its wrong image is a Kiln defect that KR-267r-1's account should have reported: a stop, to kiln-helper.
5. The scheme moves (the stream of every substitution unit changes); the coordinator rules the number as for merge-list item 5.
6. `sugar_depth_is_walk_depth` stays as a `walk/depth` test.

## 8. Spec changes

`spec/digest.md`, exact text for form A. Paragraphs not named stay as FR1 wrote them.

**§2.3, the row of the limits table for substitution units:** unchanged.

**§2.4, the site table, row 3** becomes:

> | 3 | an array bound, a vector size, an address space or a pack index in a substitution unit's root (§2.5): the expression as built. Elsewhere reserved (a value only at the pin; the limit of §2.3) |

**§2.5, replace** the paragraph "**The stream is the walk of the key's root, never of its rows.**" and the grammar under it **with:**

> **The stream is the walk of the key's root and then the key's rows.** Kiln keeps two records of a completed match (Kiln `spec/ast.md` §18.14.2, §18.14.10). The rows say what each dependent name written in what the match substitutes bound to: one row per lookup, made where the substituter resolves the name. The root is what the substitution built, where a reader sees the selections no written name has a row for: a constructor, a conversion, an implicit step. The unit reads each for what it holds (design 267r). Neither replaces the other.
>
> ```text
> stream := k: uv 1, form: uv 3, outcome: uv, deduced: list<ArgView>,
>           slots: list<Slot>, rows: list<Row>
> Slot   := 0 not reached | 1 failed | 2 list<Root>
> Root   := 1 expression: the expression as a child (§6), operands, names
>         | 2 type: the type's digest, operands, names
>         | 3 template: ArgView
>         | 4 value: ArgView
>         | 5 pack: indeterminate (substitution/pack-root)
> operands := count, then each entry as an operand unit writes it (§2.4);
>             a bound in a root is an entry of site 3
> names  := list<ref>: the declarations the names written in the root's
>           types bind, in walk order (a workaround, below)
> Row    := entry: uv, role: uv, flags: uv, what
> what   := 1, ref (the entity), then 0 or 1 and a ref (what lookup found,
>              when it is not the entity: a using-shadow, a template)
>         | 2   a built-in operator
>         | 3   still dependent after the substitution
>         | 4   indeterminate (substitution/row-unresolved)
> ```
>
> **Rows.** The rows of `subst_rows(key)`, in Kiln's order, which is the order the substitution reached the names and depends on the pattern and the arguments only (Kiln §18.14.4). `entry` numbers the row's pattern entry within the unit, from 0, in the order of each entry's first row; no source position is written. `role` is the entry's role. `flags`: bit 0 the row was reached through an alias template the pattern keeps as its expansion (`SUBST_EXPANDED`), bit 1 rewritten, bit 2 reversed (an operator's). The entity and what lookup found are each a `ref` (§4), so a rule maps them as it maps any reference. A row whose entity is a namespace or a namespace alias is not written (L1 of §2.4): a dependent lookup names no namespace, so it is the pattern's own spelling, which the partial specialisation's unit holds. How lookup found the entity (`how`, `udir`, `adl`, the routes, the naming class) is not written, as for a specialisation's own row (§2.4).
>
> A real instantiation the match triggers is not the match's: its names are rows of its own specialisation and are read by that specialisation's units. In `typename E3<T>::type`, what `E3`'s member typedef binds is in the units of `E3<n::S>` (`n8_member_typedef_underlying`). What an alias template's type-id binds is in the alias template's units, and in this unit too when Kiln gives the row (`n8_alias_underlying`).
>
> **When the rows are not whole.** A `SpecMiss` whose `spec` is `D` (Kiln §18.9.1: a name a match of `D` resolved has no row) makes every substitution unit of `D` indeterminate (`substitution/row-miss`), in addition to §2.3's handling of the miss. A row with no entity that is neither built-in nor still dependent is `substitution/row-unresolved`: a committed `PartialMatch` key has none (Kiln §18.14.2).
>
> **What a root is read for.** Its result, slot by slot (canonical types and values), and its expressions: every `decltype` and `typeof` operand, expression argument, `noexcept` operand and, in a root, every bound is an operand entry, read by the ordinary expression walk. A value Kiln computed from an expression it does not keep (`Slot::Folded`) makes the unit indeterminate (`substitution/folded`). The match also substitutes the partial specialisation's own non-type parameter types (Kiln WP-4210), for which a root has no slot: their names are rows; when such a type holds an expression operand the unit is indeterminate (`substitution/head-operand`, until Kiln gives the slot, KR-267r-2).

**§2.5, replace** the paragraph "**The names a root's sugar binds (WP-267 fix round 1).**" **with:**

> **The names a root's sugar binds (a workaround, `docs/requests/kiln-workarounds.md`).** Until Kiln accounts, per key, for every dependent name the match substitutes (KR-267r-1), a lookup that Kiln gives neither a row nor a miss would be silent. So each expression or type root still ends with `names`: what Layer S gives as `Slot::Names` (a typedef-name's typedef, a using-declaration's shadow, a class or enumeration, a template parameter) for every written type the root's walk reads, stopping where §2.4's walk stops. The list is frozen: no position is added to it, and a binding it does not read is closed by a row or reported to Kiln. A qualifier's namespace or namespace alias is not a name (so `void_t<…>` and `::acme::void_t<…>` give the same names), nor is an alias template's own name. The branch `substitution/sugar-depth` is defensive: the walk's own depth bound (`walk/depth`) fires first (`sugar_depth_is_walk_depth`). The counter `digest.substitution.names_unexplained` counts a name in this list that is neither the entity or found declaration of a row of the key nor of a non-dependent entry `D` holds; it is expected to be 0, and a non-zero count is a row Kiln did not record.

**§2.5, the table "Inside a unit, these make the unit indeterminate"** gains:

> - a miss Kiln notes for `D` (`substitution/row-miss`);
> - a row that names nothing and says why not (`substitution/row-unresolved`);
> - a value in a root whose expression Kiln did not keep (`substitution/folded`);
> - an expression operand in a non-type parameter type of `D` that the match substitutes (`substitution/head-operand`).

**§2.5 "Limits"**, add:

> - `substitution-names-by-kiln-rows`: what a name in a matched partial's arguments bound is as complete as Kiln's keyed rows. A covered site gives a row or a miss (Kiln §18.9.1); a lookup at no recording site gives neither until KR-267r-1. The frozen `names` walk and the `names_unexplained` census stand in for it meanwhile.

**§11:** the scheme stays 4 (no scheme-4 digest was ever written by a merged build). **§12:** the counters of design 267r §5.

For form B the package of §7.3 strikes the workaround paragraph, the `names` production and the limit, sets `form` 4, and adds `substitution/unaccounted` with the text Kiln's landed contract supports.

## 9. Kiln requests

kiln-helper cannot read Slip's repository. The repro bodies are the files of `267r-cxx/`; each is self-contained, compiles with clang 19 in both images (`-DB` is the wrong image), and the coordinator pastes them. Dump command for all of them: `-std=c++20 -fkiln-dump-written-refs -fkiln-written-ref-keys`.

### KR-267r-0 (a question, today): what does main record for these?

For each of the 19 proved files of `267r-cxx/`, without `-DB`: the `keys` block and the `key=` lines. Slip expects, from §18.9.1 "Completeness" and §18.14.3:

| File | Expected keyed rows under `key=partial:PP<n::S, …>` |
|---|---|
| `wa2a_*` (4), `r_ttp_default_in_qualifier` | `'X'` nns -> `n::S::X`, `'Z'` template -> `n::S::X::Z`, and `'type'` or `'value'` -> `B0`'s member |
| `wa2b_bound_sizeof_type`, `wa2b_bound_in_type_root`, `r_alignof_in_bound`, `r_noexcept_operand` | `'X'` type -> `n::S::X` |
| `wa2b_bound_qualifier_argument`, `wa2b_bound_variable_template`, `mf2_second_name_differs` | `'X'` type -> `n::S::X` (and `'value'` / `'type'`) |
| `wa2b_bound_value_binding`, `r_bound_in_function_type`, `r_designator` | `'k'` expr -> `n::S::k` |
| `r_head_nttp_type` | `'X'` type -> `n::S::X` under `key=partial:PP<n::S *, nullptr>` |
| `r_head_nttp_type_value` | `'k'` expr -> `n::S::k` |
| `n8_alias_underlying` | `'X'` -> `n::S::X`, `expanded` |
| `n8_member_typedef_underlying` | none under the key; a `spec=E3<n::S>` row |

A file with a missing row and no miss is a defect of a covered site. Slip's fix round 2 stops on it (§7.2).

### KR-267r-1 (record contract; the not-reached part is **design**): the account of a key

**Want.** For a committed `PartialMatch` key, Kiln states whether its rows are the complete list of name bindings of the match. Slip then reads rows and enumerates nothing; a missing row is a Kiln defect that Kiln reports.

**Shape.**
- The *region* of a partial specialisation `D`: the main-table entries with `REF_DEPENDENT` written in what a match of `D` substitutes: the argument list of its template-id (the bounds WP-4193 already keeps: the declaration's location and `partial_arg_ends`), and the written types of its non-type template parameters that `check_deduced_partial_nttp_types` substitutes (WP-4210). For a member partial of a class template specialisation, the region of the written partial it comes from (`written_partial_pattern`).
- At `key_scope_close` of a recording scope that completes, each entry of the region has exactly one disposition:
  1. **bound**: the buffer has at least one row for it (any flags, `SUBST_DEPENDENT` included);
  2. **not reached**: the substituter did not substitute the syntax that holds it, and says so;
  3. **unaccounted**: neither.
- Read side: `WrittenRefs::subst_unaccounted(key) -> &[WrittenRefId]` (or a count on the key: `SubstKey` has two spare bytes at 24), empty for a whole key. Dump: `keys  key=<…> rows=<n> unaccounted=<k>` and one line per unaccounted entry. Carried with the key in PCH snapshots and module images.
- A row whose entry is outside the region is `SUBST_EXPANDED` or is counted (`foreign`), so the two sets are compared in both directions.
- Spec sentence, §18.14.2: "A committed `PartialMatch` key with no unaccounted entry has, for every dependent name written in what the match substitutes, the declaration it bound, the fact that it is still dependent, or the fact that the substitution did not reach it."

**The design part: "not reached".** Legitimate cases known to me: an entry inside a pack expansion that expands to no element (`267r-cxx/r_empty_expansion_not_reached.cpp`: `PE<n::S, L<>>` matches and `Ts::X` is never looked up); a discarded statement or an unevaluated remainder inside a lambda or a requires-expression written in an argument. Kiln chooses the mechanism (a marker row, a range noted on the scope, a count). The rule Slip needs: Kiln marks an entry not reached only where the substituter itself decides not to descend. An entry Kiln cannot classify is unaccounted, never not reached. Correctness first; turning unaccounted into not-reached is reach work, scheduled by the census.

**Known silent paths this closes** (from reading main): §18.14.3 "if the scope closed meanwhile the keyed half is dropped" (a deferred overload set); any substituter path that resolves a name without calling a §18.9.4 recording site; entries of roles §18.9.1 lists as "not covered yet" (a designator, for one) when they are written in a partial's arguments.

**Census asked with it.** Unaccounted entries by role over Kiln's conformance corpus, `<bits/stdc++.h>` and libc++'s headers at C++20 and C++23, and the count of keys with one. Target 0 unaccounted; the not-reached count is information.

**Later kinds.** The same account for `Satisfaction`, `DefaultArg` and `Alias` keys when their stages open (the region is the constraint expression, the default argument, the alias's type-id). Slip's stages b to d will read rows on the same contract.

### KR-267r-2 (record): root slots for what WP-4210 substitutes

§18.14.10 gives a `PartialMatch` key "one `Args` slot per written argument". Since WP-4210 the match also substitutes the instantiation-dependent types of the partial's non-type parameters. Add, after the `Args` slots, one `Type` slot per such parameter in parameter order (a pack: one `Args` slot holding its elements' types), holding the type as substituted with its sugar, `NotReached` for a parameter whose type the match did not substitute. Repro: `267r-cxx/r_head_nttp_type_value.cpp` (`template <class T, decltype(T::k) P> struct PP<T *, P>`), and its selection-only form `template <class T, decltype(int(T())) P> struct PP<T *, P>` where `S::operator int` is the only binding: no row can carry it. Until then Slip refuses such a key (`substitution/head-operand`); the shape was not seen on lib/Support.

### KR-267r-3 (small, spec): say which declaration a row's `entity` is

§18.14.2 says a keyed row has "the same fields and meanings" as a `SpecRef`. Slip compares a row's `entity` and `found` with declarations a root's sugar names (`Typedef.decl`, `Using.shadow`, `Record`). Confirm in the spec that both are first declarations (`Ast::first`), and that `found` is the using-shadow exactly when the name was found through a using-declaration (WP-3731's list applies to keyed rows).

## 10. Effect on WP-231 / design 231r

- **WP-231 merges first and unchanged**, with `partial-match-outcome-only` and its tripwires. The merge list of `docs/wp/WP-267.md` stands; fix round 2 does all six items (§7.1 step 11).
- **231r §3.2 is superseded.** "Roots yes, rows no" was right for the pin it measured. On Kiln main the rows are the record of names and the root the record of selections. KR-B is no longer "defence in depth for Form R": it is the prerequisite of fix round 2, and it has landed.
- **231r §3.1 (KR-A) is what makes rows trustworthy at a covered site**, and the `PartialSpecDeduction` exemption "keys off" is now unreachable from Slip (keys are always on), as 231r predicted. Kiln may delete it.
- **231r row 13 / K7** (`k7_partial_pins_verify_until_kiln_wp4210`): flips at WP-271 (Kiln substitutes the head type and the partial is no longer selected for a `Nope` twin). The verify side of it, a binding in the head type, is `head_nttp_type` here, closed by rows.
- **231r §3.4 (L-set, `spec-rows-set-semantics`)**: unchanged for alias templates used outside a match. Inside a match the `SUBST_EXPANDED` rows give this unit the per-key binding, so the `swap/` shape, when written in a partial's arguments, is seen. Not a reason to change WP-231's pin of it.
- **231r §4 (miss conservation)**: unchanged; `substitution/row-miss` only names a narrower unit as well.
- **WP-153**: its §3.1 "Never both for one key: one unit, one content" is overruled for `PartialMatch` (one unit, two records, each for what it holds). Stages b to d should start from this note's division, with KR-267r-1's account for their kinds, and not from Form R alone. WP-153's Form T naming (owner, region, ordinal) is not needed: Kiln's row order names the entries.

## 11. What was not read or run

- No Kiln binary was run. That Kiln main gives the rows of KR-267r-0's table is read from §18.9.1, §18.14.3, `written_specs.rs`, `templ/order.rs` and two goldens. Fix round 2's first step verifies it, and §7.2 says what to do when a row is missing.
- I did not run Slip on the seven new `r_*` bodies, so I do not know which of them FR1 already rejects.
- The cost of a bound guard (§4.3) is an estimate without a count.
- `bound_selection_in_root` has no clang proof in `267r-cxx/` yet; the implementer adds it with `prove.py`.
- How 231r's sweep attributes a miss whose `spec` is a partial was not read in code; §3.3 only adds a cause and takes nothing away.
