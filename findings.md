**Verdict: do not merge WP-186 as trusted base at `0e324205`.** WA1 is closed as a class. WA2 is not: I found five new false `Proved` results, three in the kept-operand class and two in a related "dropped code" class that predates FR3. Every one was checked against clang++-19 (`-std=c++20`), compiling the code before and after the edit.

## Wrong answers

All are `decided(true)` claims on `K`, with `constexpr bool K = true;`. Slip says `Proved` for each.

**WA3: `decltype(auto)` sees the kept expression's form** (must-fix; check.rs:590 `fixed_object_type`, check.rs:493 `place_takes_prvalue`)
- `int x=1,y=2; int b1(){ decltype(auto) r = K ? x : y; r = 5; return x; }`. Clang returns 5 before and 1 after.
- Other variants:
  - `decltype(auto) r = K ? sm.m : sn.m;` gives 7 then 1.
  - `decltype(auto) b3(){ return K ? sm.m : sn.m; }`, used as `const auto& rr = b3(); sm.m = 9; return rr;`, gives 9 then 1.
  - `decltype(auto) r = K ? (x) : 1;` gives 1 then 5.
  - `K ? arr[0] : 1` gives 1 then 5.
  - `decltype(auto) b9(){ return K ? (x) : 1; }` gives 1 then 9.
  - `return K ? *px : 1` gives 1 then 9.
- Cause: Kiln stores a deduced variable's type without the `Auto` sugar, so the placeholder check in `fixed_object_type` never fires. It is dead code.
- Fix:
  - Refuse when the place is the initialiser of a variable whose `VarData.spec.placeholder()` is `DecltypeAuto`.
  - For returns, refuse a `return_deduced` function whose keyword is `decltype(auto)`. Kiln does not record that keyword yet (request K-new4). Until it does, refuse every `return_deduced` function except lambdas that have no written return type.

**WA7 (new this round): bit-field parent absorbed through a materialised temporary** (must-fix; check.rs:659–667)
- `struct S{int bf:4;}; int x=1; S s{3}; int b1(){ const int& r = K ? x : s.bf; x = 5; return r; }`. Clang returns 1 before and 5 after.
- `int rd(const int& r){ x=5; return r; } int b4(){ return rd(K ? x : s.bf); }`. Clang returns 1 before and 5 after.
- Cause: the conditional is a bit-field, so binding it to the reference inserts L2R plus `MaterializeTemporaryExpr`. Absorption (a) sees the L2R and admits the case, but that L2R exists only because the parent is a bit-field; `x` binds directly once the edit lands.

**WA6: volatile dropped by absorption (a)** (must-fix; same lines)
- `volatile int vy=3; int c2(){ return K ? x : vy; }`. Before the edit the read of `x` goes through a volatile glvalue; after it is a plain read. That changes observable behaviour under [intro.abstract]/6. This is standard-level: a normal program prints the same thing.
- One fix covers WA6 and WA7: at check.rs:659 also require `pbf == kbf` and equal volatile-qualification before (a) or (b).

**WA4: a lambda's implicit captures change** (pre-FR3, dropped code; must-fix)
- `int f(){ int a=1,b=2; auto l=[=]{ return K ? a : b; }; return sizeof(l); }`. Clang returns 8 before and 4 after.
- `[&]` with ints gives 16 then 8.
- A capturing type `N` whose copy constructor counts calls gives 2 then 1, both for `(K ? a : b).v` and for `if (K) return a.v; else return b.v;`.
- `[&]{ if (K) return 1; else return m; }` in a member function drops the `this` capture: 8 then 1.
- Fix: a new scan of the dropped code, next to `find_coroutine_in_*` (check.rs:1667/1782). Refuse when the dropped code lies inside a lambda with a capture-default and names an automatic variable of an enclosing function, or uses `this`.

**WA5: a dropped use no longer instantiates a template's variable** (pre-FR3; must-fix)
- `int hits; int reg(){ return ++hits; } template<class T> struct R{ static int r; }; template<class T> int R<T>::r = reg(); template<class T> int vt = reg();`
- `int f1(){ return K ? 1 : R<int>::r; }`, `int f2(){ if (K) return 1; else return vt<long>; }`, and `int f3(){ return K ? 1 : R<char>::r + 0; }` take `hits` from 3 to 0.
- Fix: refuse when the dropped code names an implicitly instantiated variable (a static member of a class template specialisation, or a variable template specialisation) that has a dynamic initialiser.

## Should-fix
- **Tests the mutants show are missing** (check.rs:638, :707): Y3 (parentheses not skipped in the `return` check) and Y6 (implicit-move walk stops at `ParenExpr`) survive. The code itself is correct; my probes of `return K ? (a) : b` and `return (K ? a : b)` are refused. Add non-`zz` tests for both, and for WA7.
- **Dead code:**
  - check.rs:684: the bit-field message branch can never be reached. A bit-field is scalar and equal canonical types mean equal unqualified types, so line 659 always takes the case first. That is why Y4 survives.
  - check.rs:590: the sugar walk in `fixed_object_type` never fires, which is why Y5 survives.
- **Messages:**
  - mod.rs:164 ("inside a template or a type such as `decltype`") is also reached by `static_assert`, `alignas`, `[[assume]]`, asm operands, array bounds, `noexcept` and `explicit(bool)`. It is wrong for the first four.
  - check.rs:678/690: `type_display` drops cv, so the message reads "int LValue where … int LValue".
  - layout.rs:283: closures are named "`sizeof` of ``" or "of `f3`" (the enclosing function).
  - repr.rs:397/405/431 say "unsigned type `enum EB`" for an enum based on `bool`.

## Notes
- **Elision:** `M n1(){ M a,b; if (K) return a; else return b; }` is `Proved`; the copy count goes from 2 to 0. The standard permits this elision, but §11 should say whether edits that enable it are allowed.
- **Coverage losses:**
  - `enum class EC : bool` compared with `==` is `NotEvaluable`.
  - A claim on a range-for's range initialiser is refused as "not the condition".
  - A plain `bool` root rejects `Signed(1)` while `enum : bool` accepts it. That is inconsistent, but it refuses rather than proves.
- **Lookup:** x5-3, x5-4 and x5-14 are unique by [namespace.qual]/2, but Slip calls them ambiguous. That is an over-refusal, and rare.

## Re-check c items
- **WA1:** closed.
- **WA2:** open (WA3, WA6, WA7). WA4 and WA5 are a separate class that predates this round.
- **SF-1:** the test was added (`fr3_sf1_inline_namespace_overload_is_ambiguous`). X5 still survives but is equivalent in outcome.
- **SF-2:** the orphan message is accurate; the NotReached message is not accurate for every case.
- **N-b:** closed.

## Q1: WA1 and WA2
**WA1 is closed.** Every path I tried was either correct against clang (x86_64 `static_assert`) or refused:
- variable initialisers from `sizeof`: const global, local and static member, read in the claim;
- `sizeof...` and `sizeof` in a callee's return-type template argument;
- `alignas` and packed members, aligned typedefs, `#pragma pack`;
- `offsetof` with an array index or a nested member, and on template specialisations;
- layout traits, which are refused on uncached records and bit-fields, and `__builtin_is_corresponding_member`, which is `NotEvaluable`;
- pointer arithmetic over arrays of uncached records, `_BitInt` and vectors;
- `_BitInt(65)`/`(129)` members in cached records;
- `sizeof` of a closure, which is refused;
- `bit_cast` of cached records.

**WA2 is open.** Besides the wrong answers above, all of these were correct or refused:
- implicit move: `return (K ? a : b)`, `K ? (a) : b`, parameters, a lambda, a structured binding, `static`, an rvalue reference, `throw`;
- overloads `h(int/long)` and `k(&/&&)`, `g(r)` through `auto&` and cv, `kb(K && bo)`;
- `&`, `++`, `sizeof`, promotion, references to arrays, function lvalues, `co_yield`, and a template argument (NotReached).

## Q2: X5
X5 drops inline and unnamed-namespace children from the lookup scope set (roots.rs:275, :283). I tried 14 variants, covering everything the brief listed plus nested, reopened and directive-only namespaces. All 14 give `AmbiguousRootCallee` with or without X5. Only the reported `count` changes:

| Variant | Count with X5 off | Count with X5 on |
|---|---|---|
| x5-3 | 4 | 2 |
| x5-5 | 5 | 2 |
| x5-6 | 5 | 2 |
| x5-9 | 5 | 3 |
| x5-13 | 3 | 2 |
| x5-14 | 5 | 2 |

Why it is equivalent, in a form a later reader can check:
- Kiln's lookup table for a namespace already includes the members of its inline namespaces.
- Unnamed-namespace functions keep the spelled qualified name.
- `redecl_context` attributes a using-declaration to its target.

So at least two candidates survive in every variant. `count` is documented as a lower bound, so the change is not observable in the outcome. To check, run `x01_x5_lookup_variants` in `probes/zz_rev186d.rs` with and without X5. O3 and X6: roots.rs did not change this round, so the earlier arguments stand.

## Q3: over-refusals
No WP-186 fixture claim, and none that 09's migration would make, reaches a refused prvalue place. 09 makes no neutral or decided claims. 07's flag-removal shapes have prvalue kept operands. The shape real claims are most likely to hit is a call or operator argument: `f(flag && enabled_)`, `f(flag ? kA : 0)`, `os << (flag && b)`. The narrowest rule that admits it: admit an argument of `CallExpr`, `CXXMemberCallExpr`, `CXXOperatorCallExpr` or `CXXConstructExpr` whose resolved parameter has a non-reference object type, and that is not an ellipsis argument. Reference binding and `sizeof` are rare; keep refusing them. Deduced-`auto` lambdas are admitted today only because the sugar is dropped; that happens to be correct for `auto`.

## Q4: SF-2 and N-b
- SF-2: see the mod.rs:164 should-fix. The orphan message is accurate wherever it fires.
- N-b: `Signed(1)` does not widen. `Bool(true)`, `Bool(false)`, `Signed(0)`, `Signed(1)` and `Unsigned(1)` are accepted correctly. `Signed(2)`, `Signed(-1)`, `Unsigned(2)`, `Unsigned(256)` and `Signed(257)` all give `InvalidRootValue`.

## Q5: mutation table
53 mutants: 46 killed, 7 survived. The implementer's 47 reproduce exactly: 44 killed, with O3, X5 and X6 surviving. Some kills also failed the flaky `counterfactual_oracle_*` tests; every one of those had a non-`zz` kill as well, and the flaky failures were not counted.

| Mutants | Result | Killed by (example) |
|---|---|---|
| M2 | killed | fr2_m2_non_manifest_fold_continues_past_pointer_conversions |
| R1 R2 R3 | killed | fr1_w3_s4_negative_root_matching_kills_r1_r2_r3 |
| K1 | killed | fr1_s5_side_effects_both_positions_kill_e1_e3_e4_e5, fr1_m1_k1_k2_catch_unwind_no_panic_and_diagnostic |
| E1 | killed | fr1_s5_side_effects_both_positions_kill_e1_e3_e4_e5 |
| nW1 | killed | fr1_w1_adversarial_template_variants |
| nW3 nW3v | killed | fr1_w3_p02_p18d_ambiguous_callees_and_virtual_dispatch |
| nW4 | killed | fr1_w4_adversarial_fp_variants |
| nW5 | killed | fr2_sf5_nw5_stmt_expr_refused_by_effects_scan_alone |
| nM1 | killed | fr1_m1_k1_k2_catch_unwind_no_panic_and_diagnostic |
| O1 | killed | fr2_sf5_o1_enumerator_value_typed_by_enum |
| O2 | killed | fr1_w2_s2_root_value_range_and_kind_validation |
| O4 | killed | fr2_na_fp_pragma_fallback_names_active_pragma |
| O5 O6 | killed | fr2_sf5_o5_landed_place_in_template_not_proved, fr2_sf5_o6_assumed_site_in_template_not_proved |
| O7 O8 | killed | fr2_w7_type_held_template_contexts_not_proved, fr1_w1_adversarial_template_variants |
| W6 W6a W6b X7 | killed | fr2_w6_class1_variants |
| W7 | killed | fr3_sf2_orphan_duplicate_has_its_own_message, fr2_w7_class2_variants |
| W7b W7c | killed | fr2_w7_type_held_template_contexts_not_proved, fr1_w1_p18a_p18b_p18c_templates_not_proved |
| W8 W8b W8c X8 | killed | fr2_w8_class3_variants |
| SF1 SF1b X2 X3 X4 | killed | fr2_sf1_enum_value_range |
| SF2 | killed | fr2_sf2_internal_linkage_roots_refused |
| SF3 | killed | fr2_sf3_const_store_restored_after_caught_panic |
| N-a N-a2 | killed | fr2_na_fp_pragma_fallback_names_active_pragma |
| X1 | killed | fr1_w1_adversarial_template_variants |
| F1 F2 | killed | fr3_wa1_conditions_and_layout_reading_builtins |
| F3 F4 | killed | fr3_wa2_kept_operand_type_and_category |
| O3 X5 X6 | survived | equivalent (Q2) |
| Y1 (mine): attributed typedef admitted | killed | fr3_wa1_conditions_and_layout_reading_builtins |
| Y2 (mine): user-defined conversion peeled | killed | fr3_wa2_kept_operand_type_and_category |
| Y3 (mine): `return` check skips no parentheses | survived | test gap; the code is correct |
| Y4 (mine): bit-field check reads the parent only | survived | equivalent (branch unreachable); the real hole is WA7 |
| Y5 (mine): placeholder types counted as fixed | survived | equivalent (dead code); this is how WA3 gets through |
| Y6 (mine): implicit-move walk stops at parentheses | survived | test gap; the code is correct |

## Q6: regressions
All pass:
- `slip_digest --lib`: 363 passed. The flaky test did not fail in this run.
- `slip_digest --test claims`: 73 passed.
- `slip_digest --test fold_differential`: 9 passed. The pins hold: `kiln_only=4`, `checker_only=79`, `disagreements=0`.
- `slip_model --test claims`, `--test declared`, `--test formats`: 6, 33 and 48 passed.
- `slip_verify --test claims`: 2 passed.

## Kiln findings
- **K-new1** is still open: `ReadOnlyBridge` defaults to `sizeof` 0 and `alignof` 1. Slip works around it with the layout list.
- **K-new4** (feature request): record the placeholder keyword for deduced function return types. Variables already have it in `VarPlaceholder` (kiln_ast decl.rs:1023–1106); functions have only `return_deduced` (decl.rs:941–946). Standalone reproduction: `int x; auto f1(){ return (x); } decltype(auto) f2(){ return (x); }`. Clang gives `f1` an `int` result and `f2` an `int&` result. Kiln marks both the same way, so a tool cannot tell which keyword was written.
- **Fidelity note, not a defect:** for `decltype(auto) r = x;` Kiln stores `int` without clang's `AutoType` sugar.
- No other Kiln defect was found.

## Housekeeping
- The worktree is clean (`git status --short` is empty) at `0e324205`, and `/build/slip-helper/zz-186d` has been removed.
- All files are under `/Volumes/AgentWork/slip-helper/.build/review-186/d/`:
  - probes in `probes/` (`zz_rev186d.rs`, `zz_y4.rs`, `zz_rev186c.rs`, `zz_rev186c2.rs`, `zz_fr3_variants.rs`);
  - clang programs in `cpp/` (`zz_y4b.cpp` is the WA7 program);
  - the mutation run in `mut/run6.log`, my mutants in `mut/muts6.py`;
  - the regression log in `reg.log`.