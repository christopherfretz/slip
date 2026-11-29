# WP-106 fix round 2 re-check (neon PR #21, gated merge `388a295c`)

## Verdict

**Do not merge as trusted base.** There are two blockers:

1. **The gate failure you reported is not a regression in this fix round, but it does need a test fix.** WP-156, merged from main, conflicts with two equal fixtures from WP-106.
2. **Seven silent wrong equals remain.** They are all K1 (`_Atomic` in a non-dependent `__typeof_unqual__`) at the heads of class-template explicit specialisations and explicit instantiations.

The fixes this round claims (WA1–WA3, MF1, SF1–SF5) are closed. The memo is order-independent. Neon's four sweep fixes are right and each one is pinned. Q6 is green apart from the gate failure.

## The gate failure (asked to address first)

- **What emits the `v::<operands>` row:** WP-156's operand units, not this round. Neither `8e26164e`, `c4ff5661` nor sweep fix #3 (`decl_ref_extra_lost_sugar`) is involved. `__typeof__(a)` writes a reference to `a` into the derived unit `v::<operands>`. The pairs `equal/TypeOfOperand/Expr` and `Expr.0` date from `a2ff1ccc`, before WP-156 existed.
- **Bisect:**
  - `8e26164e` (no WP-156) passes.
  - `0d242097` fails. That is the merge of main `7bf430e5`, which brought WP-156.
  - `d727c332` and `388a295c` fail.
  - Main `7bf430e5` on its own, with only the two `t.cpp` files copied in, also fails.
  - `d727c332` and `388a295c` have the same `slip_digest`, `slip_kiln` and Kiln. **Neon's green-ci claim for `d727c332` does not reproduce.**
- **Can it hide a wrong equal?** No. The main unit `v` stays equal. The extra row is a derived difference, a stricter result that the design intends.
- **Minimal fix:** use literal operands.
  - `Expr`: `__typeof__(0) v;` against `int v;`
  - `Expr.0`: `__typeof__(1)` against `__typeof__(0)`
  - I checked that both pass as equal. Optionally, move the original pairs to `differ` with `derived-removed v::<operands>` and `derived-changed v::<operands>`.

## Wrong answers (must-fix)

Every one of these is silent: side B has no indeterminate unit, and `seen but not expected` is empty. I checked each pair with `clang++-19 -std=c++20 -fsyntax-only`; the files are in `cpp/k1_heads.cpp`, `k1_more.cpp` and `k1_redecl_spec.cpp`. clang reads `__typeof_unqual__(_Atomic int)` as `int`, so side B names `X<int>`; Kiln reads it as `_Atomic int`.

- **r01**
  ```cpp
  template <class T> struct X { static constexpr int v = 0; };
  #ifdef B
  template <> struct X<__typeof_unqual__(_Atomic int)> { static constexpr int v = 1; };
  #else
  template <> struct X<_Atomic int> { static constexpr int v = 1; };
  #endif
  int use = X<int>::v;   // clang: 1 against 0; Slip: equal
  ```
- **r04:** `template struct Y<__typeof_unqual__(_Atomic int)>;`, an explicit instantiation.
- **r28:** `extern template struct Y<__typeof_unqual__(_Atomic int)>;`
- **r29:** `template <> int X<__typeof_unqual__(_Atomic int)>::s = 5;`, where the sugar is in the declarator's qualifier.
- **r30:** `template <> template <> struct O<int>::I<__typeof_unqual__(_Atomic int)> {...}`
- **r31:** the specialisation is declared with the sugar, then defined plain.
- **r33:** the specialisation is declared plain, then defined with the sugar.

**Fix, which I prototyped and then reverted.** In the Specialization arm of `templ.rs` `templ_link`, after `spec_info(w, s, &info)`, scan the written arguments:
```rust
if let Some(l) = w.ast.templates.args_as_written(d) {
    s.absorb(crate::types::lost_sugar_args_cause(w.ast, l));
}
```
This closes r01, r04, r28, r30 and r31. It cannot close the other two, because Kiln does not keep what they need:
- **r29:** Kiln keeps no qualifier for the declarator (K5).
- **r33:** with `clang_compat >= 22`, Kiln keeps the first declaration's `args_as_written` (K4).

Until Kiln fixes K1, K4 or K5, those two need a refusal keyed on the declaration kind: refuse any explicit specialisation or instantiation of a class template, or a member specialisation, whose arguments contain `_Atomic` or an address space.

## Should-fix

- **SF-A, cost (Q4).** Every call to `type_digest` runs `lost_sugar_cause` again, with no memo across calls. FR2 also removed the skip for non-dependent types, so every non-dependent sugared type is now scanned. Within one scan there is no dedupe for Nns, TName or Args. Evidence:
  - The existing directory `indeterminate/_/typedef-alignment-bound`, a chain of 4,200 typedefs, now takes **11.9 s**, against under 2.9 s for the whole suite on main. The cost is quadratic in the chain length.
  - On `probes_eq/zz_stress_decltype_call` (`using L = decltype(h(<4000 zeros>))` with 1,000 uses), the test takes 0.35 s on main and 5.5 s at `388a295c`.
  - Fix: memoise `lost_sugar_cause` per type id in `Walk`. It is a pure function of the AST, so it stays order-independent like the profile memo.
- **SF-B, new over-refusal.** The scan stops at `NODE_LIMIT` (10,000 steps). With 6,000 arguments in the same call (`zz_stress_decltype_call6k`), main gives equal and determinate. At `388a295c`, all 404 units become indeterminate with `walk/depth`. This fails closed, but it is a regression. Fix: give the scan its own budget, or ask Kiln for a "contains `typeof_unqual`" flag on types and expressions (K7), which would make the scan O(1) almost everywhere.
- **SF-C, mutants that only my probes kill.** Add these probes to the suite:
  - r07 (Y43, the noexcept expression scan);
  - r26 (Y24b, redeclarations after the first in `keys.rs`);
  - y30 and y44 (Y30, the DeclRef qualifier in the scan);
  - y35 (Y35, `__typeof_unqual__(lvalue of type _Atomic int)`).

  Without them, each of these mutants gives a silent wrong equal.

## Notes

- **A Kiln panic, not from WP-106.** `template <class... Ts> auto g(Ts... ts) -> decltype(ts...[0]);` panics with "PackIndexingExpr has no single operand". The path is `kiln_ast::dump::names::AstNames::expr` → `ExprArena::operand`, reached from `slip_digest::names::Names::function_template` → `print_type`. Probe: `probes/zz_y02k_kiln_pack_index_name`.
- **Probe-named files on main.** Main tracks `crates/slip_digest/tests/owned_lists/zz_p08_static_same_file` and `zz_p10_friends_externs`, from WP-172 FR1 `b88ed32a`. They clash with the `zz_` cleanup convention: my cleanup deleted them by accident, and I restored them.
- The lambda arms (Y06, Y08, Y11, Y15, Y17) are masked today: every probe that reaches them is refused earlier with `undeclared_local`.

## Q1: closure

**WA1–WA3, MF1 and SF1–SF5 are closed.** All of the predecessor's probes are caught at HEAD, or give the result clang gives:
- n18 is caught through `spelling/friend-name`.
- n28 and p16 are correctly equal.
- p03 and p12 are correctly added or removed.
- MF1 no longer panics.

My positions, and how each came out:
- **Caught or correct:**
  - specialisation and instantiation heads for variable and function templates (r02, r03, r25);
  - `alignas(type)` (r05, r06);
  - non-dependent noexcept (r07) and `explicit(bool)` (r08);
  - using-declaration qualifiers, K1 and K3 (r09, r12);
  - conversion-function names (r10);
  - friends (r11, r21);
  - deduction guides (r13);
  - lambda captures (r14, r15);
  - fold (r17);
  - bit-field width (r18, y12);
  - alias templates (r19);
  - class-scope specialisations (r20);
  - designated initialisers (r22);
  - structured bindings (r23);
  - NTTP pointer types (r24);
  - redeclarations with the sugar second (r26, r27);
  - include and declaration order (o6, o7, o8);
  - y05, y06, y08, y11, y13, y15, y17, y02b, y30, y35 and y44.
- **Wrong:** the class heads listed under "Wrong answers".

## Q2: sweep fixes

All four are right. Each of SW-M1..SW-M4 is killed by a standard directory. The `redecls_of` scan in `keys.rs` fails closed: any one sugared redeclaration poisons the key (r26, r27). Only r26 pins the redeclarations after the first (Y24b).

## Q3: determinism

The memo maps `ProfileId` to the cause of that profile's `first_expr`. It is a pure function of the AST.
- The temporary test `walk_files_in_two_orders` gave fwd == rev on all 66 sides.
- Changing include order or declaration order changes clang's own meaning (the first spelling wins, which is also K2). The digest matches clang in each case (o6, o7, o8).

## Q4: cost

Wall times in seconds. The host was shared, so treat them as approximate.

| target | main `43cec8fc` | before `c7f60e71` | after `388a295c` |
|---|---|---|---|
| `--lib` | 74.2 | 67.0 | 138.0 |
| `indeterminate` | 2.9 | 3.0 | 12.5 |
| `differ` | 14.0 | 9.5 | 18.8 |
| `equal` | 1.4 | 1.6 | 2.7 |
| `pitfalls` | 58.2 | 29.8 | 59.0 |
| `tables` | 1.5 | 1.3 | 1.7 |

Of the 12.5 s in `indeterminate`, 11.9 s is the single directory `typedef-alignment-bound`. The `--lib` sweeps go over every test directory, so they pay for it too. The scans do visit nodes more than once: there is no dedupe across calls and none for Nns, TName or Args (SF-A).

## Q5: mutation table

I ran `differ`, `equal` and `indeterminate` with the probes present, and `--lib` for the survivors where noted. Each mutant was reverted with `git checkout`.

**Killed by a standard directory:**
- the predecessor's: F01, F03, F07, F18a, F18b, X06, X08, X13, X14, X15;
- the predecessor's, adapted to the current code: F06', X01', X04', X05', X07', X11', X12';
- neon's sweep mutants: SW-M1, SW-M2, SW-M3, SW-M4;
- mine:
  - Y01 (constant memo key) and Y02 (memo never scans);
  - Y04 (CompoundStmt) and Y07 (ExprStmt);
  - Y25 (Atomic) and Y26 (ExtQual);
  - Y28 (MemberExpr qualifier) and Y29 (DeclRef qualifier);
  - Y37 (StmtExpr);
  - Y40 (`type_digest` absorbing `lost`);
  - Y46 (Typedef underlying).

**Killed only by unit tests:** F20a (`the_bytes_are_pinned`, `unreachable_rows_are_written`) and F22b (`unreachable_rows_are_written`).

**Killed only by my probes:** Y43 (r07), Y24b (r26), Y30 (y30, y44), Y35 (y35), Y44 (y44).

**Not viable:** X10 does not compile, because the match is exhaustive.

**Survived:**
- **Equivalent:** X03 (as the predecessor found).
- **Unpinned:** X09, X02' (the PackIndexingExpr operands; y02b is caught another way), Y32, Y33 (also with `--lib`), Y05, Y06, Y08–Y19, Y20, Y21, Y21b, Y22, Y23, Y24, Y27 (DependentAddrSpace), Y36, Y45.
- I applied Y05, Y09, Y10, Y12, Y13, Y32 and Y33 to my y-probes, and nothing changed: the main walk sees the same sugar another way. I found no wrong answer hiding behind any survivor.

## Q6: regressions at `388a295c`, clean tree

- `slip_digest --lib`: 369 passed.
- `--test indeterminate`, `--test tables`, `--test differ`: ok.
- `--test equal`: **fails**, only `equal/TypeOfOperand/Expr` and `Expr.0` (see "The gate failure").
- `slip_cli --test pitfalls`: 21 passed.

## Variant pairs added

All of these were checked against clang. Results:
- **Silent wrong equal:** r01, r04, r28, r29, r30, r31, r33.
- **Caught or correct:** r02, r03, r05–r27, o6–o8, y05, y06, y08, y11, y12, y13, y15, y17, y02b, y30, y35, y44.
- **Kiln panic:** y02k.

## Kiln findings, with reproductions

- **K1 (open):** `__typeof_unqual__(_Atomic int)` becomes `_Atomic int`; clang gives `int`. Reproductions: r01–r33 and y35.
- **K2 (open):** `DependentBitInt` keeps no written width, so the first spelling wins. clang 19 does the same (`cpp/ord_*.cpp`).
- **K3 (open):** a dependent `__typeof_unqual__(T)` canonicalises to `T`.
- **K4 (new):** keep the written arguments of every declaration of a class explicit specialisation or explicit instantiation, not only the first. Reproduction: r33.
- **K5 (new):** keep the qualifier's NnsId on a declarator that names a member specialisation. Reproduction: r29.
- **K6 (new, a panic):** printing the name of a function-template signature that holds `ts...[0]` asserts in `ExprArena::operand`. Reproduction: y02k.
- **K7 (request):** a type and expression flag for "contains `typeof_unqual`", so Slip can prune the scan (SF-A, SF-B).

The worktree is clean at `388a295c` with Kiln at `040bc36bf`. `/build/slip-helper/zz-106c` and the temporary `cc106c-*` directories are removed. Everything is in `/Volumes/AgentWork/slip-helper/.build/review-106/c/`: `probes/`, `probes_eq/`, `cpp/`, `mut/` (`*.log`, `*.y.log`, `*.lib.log`), `logs/` (`q6_*`, `stress_*`, `indet_times_after.log`, `mut_run2.log`), and the scripts in `tools/` (`mutate.py`, `mutsumm.py`, `q6.sh`, `stress2.sh`).