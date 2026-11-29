## WP-106 fix round 3 re-check d (head `da0acf3f`, main `afe395aa`, Kiln `040bc36bf`)

I could not write `/Volumes/AgentWork/slip-helper/.build/review-106/d/findings.md`: the harness refuses report files from subagents, so the findings are below. All probes, logs, the mutation output and the tools are under `/Volumes/AgentWork/slip-helper/.build/review-106/d/`.

### Verdict

**Do not merge as trusted base.**
1. **Silent wrong equals remain**, in the class this round says it closes: K1 sugar where Kiln keeps no written form. Here that form is a constant Kiln folds: a `_BitInt` width, a `vector_size` or `ext_vector_type` size, or an `address_space` number.
2. **MF2 case 1 over-refuses at corpus scale**, with no `__typeof_unqual__` anywhere. libc++'s C11 atomics instantiate `std::addressof<… _Atomic(T)>`, which case 1 refuses. At least ~500, and up to 2,369, of the 4,069 corpus TUs would never be Verified. Case 1 is also redundant with case 2.

Everything else this round claims is closed. The memo is order-independent. Cost now matches main. Q6 is green.

### Wrong answers (must-fix)

In each probe, side B has no indeterminate unit and Slip gives a silent equal. clang reads `__is_same(__typeof_unqual__(_Atomic int), int)` as 1; Kiln reads it as 0 (K1).

**Proofs:**
- Each `#ifdef PROOF` block passes `static_assert` under `clang++-19 -std=c++20` on both sides (`logs/proof_d.log`, `logs/proof_e.log`).
- For the probes without their own assertions, `d/cpp/wrong_extra.cpp` holds them. It passes with and without `-DB`.

**`_BitInt(8 + __is_same(…))`: clang `_BitInt(9)`, Kiln `_BitInt(8)`.**
- d01: variable.
- d01b: parameter.
- d01c: in a body.
- e02: return type.
- e03: member (sizeof 2 against 1).
- e04: member of a template pattern.
- e05: a cast in a body.
- e07: through a macro.
- e08: `unsigned`.
- e11: `decltype` of a cast.
- d09c: lambda parameter.
- d10b: function-pointer parameter.
- d13: deduction-guide result. `G g(0)` is `G<_BitInt(9)>` under clang and `G<_BitInt(8)>` under Kiln.

**Vector sizes**
- d02: `typedef int V __attribute__((vector_size(__is_same(…) ? 16 : 8)))`, sizeof 16 against 8.
- e06: the same on a variable.
- d02b: `ext_vector_type`.

**Address space**
- e01: `__attribute__((address_space(1 + __is_same(…)))) int *p`, address space 2 against 1.

**Cause:**
- `TypeView::BitInt`, `Vector` and `ExtQual` hold only the folded value.
- `leaf_clean` (`types.rs:1331`) skips them because they are canonical and non-dependent.
- `expand` pushes no expression for them (`types.rs:1535` Vector, `types.rs:1566` ExtQual, `types.rs:1667` BitInt).
- MF2 does not help: case 2 refuses only specialisations.

**Proposed fix**, in order of preference:
- **(a)** Bump the pin to Kiln WP-3735 (`5cc1184e4`) and delete MF2 and the K1 arms. With K1 fixed, the folded values match clang.
- **(b)** Interim: when `w.holds_unqual_typeof()`, make every unit of the TU indeterminate. In `unkept_args` (`templ.rs:697`), drop the `within_held_spec` condition when `any` is set, and cover the units that are not declarations too.
  - It does not depend on where the sugar is.
  - It costs essentially no verdicts: the gate needs an unproven `__typeof_unqual__` that is written somewhere. The scan already refuses the unit that writes it, so the TU is not Verified anyway.
  - It costs 0 LLVM TUs (see Q2).
- **(c)** Narrower: under the gate, give canonical BitInt, Vector, ExtVector and ExtQual a cause in `leaf_clean`. This is still a pure function of the AST, but it is limited to the positions found so far.

### Should-fix

**SF-1: case 1 over-refusal (`templ.rs:725–760` `within_held_spec`, the `args_hold_ext_quals` branch; `templ.rs:791` `ext_quals_in`).** This is the most urgent should-fix.
- **The probe:**
  - q2l (libc++ 19's `cxx_atomic_impl.h` shape, used the way `Statistic.h` uses it) refuses `std::addressof<const volatile _Atomic(unsigned long)>` and its `<definition>` on **both** sides, with `SpecInfo/args-unkept`.
  - q2m, the same shape with no use, is clean.
- **Corpus estimate** (include closure over the compile database):
  - `Statistic.h` reaches 321 TUs. `TrackingStatistic` is a non-template class whose inline members call `fetch_add`, `load` and `store`, so they are always instantiated.
  - `ManagedStatic.h` reaches 219 TUs.
  - Some header naming `std::atomic` reaches 2,369 of 4,069 TUs.
  - In all of these, verify step 1 makes the TU never Verified.
- **Redundant:**
  - R-MF2-ext (case 1 off) over 247 probes gives no new silent equal. Only x05 changes: it becomes the correct added/removed answer.
  - R-MF2-gate (case 2 off) does give silent equals: d13b, d24, m2, w05 and x03.
  - K1 needs an unproven `__typeof_unqual__` and an `_Atomic` or address-space type, which is exactly case 2's gate.
- **Fix:** delete case 1 (`args_hold_ext_quals`, `type_holds_ext_quals`, the case-1 use of `ext_quals_in`, and the `ext_quals` memo), or gate it on `any`. Then make `indeterminate/_/atomic-specialisation-refused` a determinate pair.
- **Effect on the nine changed expectations:** all of them write `__typeof_unqual__`, so they come from case 2 and stay.

**SF-2: D2 survives and gives a wrong equal.** D2 drops `ExtQual` from the gate's ext kinds (`types.rs:1232`).
- My probe `probes6/zz_m2_addrspace_k4` is K1 over `address_space(1)` at a K4 position:
  - At head it is caught (`X<false>`: `args-unkept`).
  - Under D2 it is a silent equal (clang proof: `X<true>().f()` is `long` against `int`).
- Fix: add it as a standard directory, e.g. `indeterminate/_/typeof-unqual-addrspace-k4`.

**SF-3: unpinned mutants that give no wrong answer.** No standard test kills these, and none changed any of the 247 probes:
- D5: `holds_written_expr` drops `Pack` (`types.rs:1268`). The probes m5 and m5b are caught another way.
- D8: the friend Function-type arm (`templ.rs:~709`).
- D6: `ext_quals_in` ignores `Pack`. Moot if SF-1 lands.

Pin D5 and D8 if a reachable shape exists, or record them as unpinned in the spec's mutation table.

### Notes

- **d12 over-refusal.** `Drop<const __typeof_unqual__(_Atomic int)>`, an alias that drops its argument, has the same meaning in clang but `k` is refused. The scan is syntactic. This shape has 0 occurrences in libc++ and LLVM.
- **D9 (`>=` for `>` in the bound) is equivalent in effect.** It only moves the cut-off at height exactly 2^15, which fails closed either way. Its first `--lib` "kill" was the known flaky `records::tests::counterfactual_oracle_unions_cf_all_hits`. Rerun alone, it survived.
- **The u-series' caught status is trivial at TU level**, because the `UQ` alias unit is refused on both sides. Read their unit-level lines instead.
- **K3 is not a wrong answer at clang 19.**
  - `cpp/k3a.cpp`: clang 19 reports `Pa<T, const T>` against `Pa<T, const __typeof_unqual__(T)>` as a redefinition, and does the same for `f(T*, T)` against `f(T*, __typeof_unqual__(T))`.
  - `cpp/k3b.cpp`: `Pa<volatile int, const int>::v` is 0.
  - So k01 and k02 are equal under clang. Slip refuses them, which is an over-refusal only. k03 is the same.
- **The real `<atomic>` cannot be tested in snippets.** `-isystem` is refused, and Kiln has no default libc++ path (q2i/j/k: "file not found"). So Q2 rests on greps and on the shapes q2e, q2f, q2l and q2m.

### Status of re-check c's items

- **G:** closed. Both fixtures pass as equal, and the moved pairs are correct `exact derived` pairs.
- **MF1 (r01, r04, r28, r30, r31):** closed by the scan of `args_as_written`. All are caught.
- **MF2 (r29, r33):** closed by case 2. They are still caught with case 1 off.
- **SF-A:** closed. `typedef-alignment-bound` takes 2.2–2.3 s, against 11.9 s in round 2, and the linear unit test pins it.
- **SF-B:** closed. The 6k probe is equal and determinate (175 ms).
- **SF-C:** closed. All five directories are added, and Y43, Y24b, Y30, Y35 and Y44 are each killed by a standard directory.
- **`zz_p08`/`zz_p10`:** renamed, closed.
- **K6 panic:** still there (y02 and y02k: "PackIndexingExpr has no single operand"). It is a Kiln issue.
- **Lambda arms:** unchanged, by ruling.

### Q1: is the class closed?

**No.** I re-ran all of re-check c's probes and the implementer's 190: my 191-probe re-run (190 plus my y02k) matches the implementer's `probes_final.summ`.

**Probes beyond those, all caught or correct:**
- d03, d03b, d03c, d03d: `alignas` and `aligned` expressions.
- d04: array bound. d05: enumerator. d06: `if constexpr`. d07: default argument.
- d08 and d08b: `noexcept`.
- d09 and d09b: lambda parameter.
- d10: function-type parameter, with `const __typeof_unqual__`, because clang 19 cannot parse it at the head of a type-id.
- d11 and d11b: concepts.
- d12b, d13b.
- d20–d28: `__is_same`, typedef chains, `decltype`, variable templates, `is_same_v`-like traits, `noexcept`, concept-ids and function types in specialisations.
- e09: `enable_if` attribute.

**Not caught:** the folded-constant positions under "Wrong answers". e10 (matrix types) is not applicable, because Kiln has no `-fenable-matrix`.

### Q2: MF2's breadth and its cost

**Usage in libc++ and LLVM:**
- libc++ uses `_Atomic(_Tp) __a_value` (`__atomic/cxx_atomic_impl.h:274`) under `_LIBCPP_HAS_C_ATOMIC_IMP`, which is always on under clang, and calls `std::addressof(__a->__a_value)` throughout.
- `<atomic>` arrives through `<memory>`, `<vector>`, `<algorithm>`, `<functional>`, `<deque>`, `<list>` and `<ostream>`. `<ios>` includes `<__atomic/atomic.h>`.
- `__typeof_unqual__` appears nowhere in libc++ or in LLVM code, only in clang's implementation and `TokenKinds.def`.
- LLVM's `_Atomic` hits are comments.
- Address spaces appear only in `offload/DeviceRTL`, which is not in the compile database.

**Case 2 is TU-wide only when both kinds are present.** I checked each combination:
- q2a (only `_Atomic`): nothing refused.
- q2b (only a dependent `typeof_unqual`): only `UQT` is refused.
- q2d (a cv-only `typeof_unqual` plus `_Atomic`): nothing refused.
- q2f (an `_Atomic(T)` member only): nothing refused.
- q2c and q2e (both kinds): every specialisation is refused.

Case 2 costs about 0 corpus TUs.

**Recommendation:**
- **Case 2:** keep its breadth until WP-3735 is at the pin, and widen it to the whole TU (MF fix (b)).
- **Case 1:** remove it now (SF-1). It costs roughly 12–58% of corpus TUs and buys nothing.

### Q3: SF-A and SF-B

**Order independence**
- o9 (14 declarations, reordered between sides) gives the same 20 indeterminate units with the same causes on both sides.
- The unit test `the_scan_is_independent_of_order` also covers it.

**The `1 << 15` bound**
- h1 (a 20k chain with the sugar at the deepest leaf) finds `TypeOf.unqual`, the same as an unbounded scan.
- h3 (20k, clean) is equal.
- h2 (40k) gives `walk/depth` on both sides, which fails closed.
- The bound counts height, not node count. On LLVM it is unreachable in practice: generated tables are flat lists, and bracket and instantiation depths are far smaller.
- Under the bound the result is the unbounded one. A node's result is its own cause, else its first child's cause in a fixed order, and nothing is cut below the limit.

**Timings** (debug build, ms, three runs each):

| | head `da0acf3f` | main `afe395aa` |
|---|---|---|
| `typedef-alignment-bound` | 2298 / 2216 / 2291 | 2304 / 2298 / 2307 |
| `zz_stress_decltype_call` | 305 / 306 / 307 | 322 / 313 / 341 |
| 6k probe | 174 / 178 / 175, equal | 168 / 172 / 172 |

Head and main are within noise.

### Q4: the nine expectations and the two G pairs

All are correct refusals, not tests bent to pass. Every one of the nine TUs writes `__typeof_unqual__` together with `_Atomic`. Only `atomic-specialisation-refused` depends on case 1, and it pins the over-refusal itself (see SF-1).

### Q5: mutation table

**Killed by a standard directory** (differ, equal or indeterminate):
- F01, F03, F07, F18a, F18b.
- X06, X08, X14, X15.
- F06′, X01′, X04′, X05′, X07′, X11′, X12′.
- SW-M1, SW-M2, SW-M3, SW-M4.
- Y01, Y02, Y04, Y07, Y24b, Y25, Y26, Y27, Y28, Y29, Y30, Y35, Y37, Y40, Y43, Y44, Y46.
- R-MF1, R-MF2, R-MF2-ext (killed only by `atomic-specialisation-refused`), R-MF2-gate, R-KEY, R-WEXPR.
- D1 (`&&` → `||` in the gate), D3 (`within_held_spec` ignores partial specialisations), D7 (no `ctx` climb in `ext_quals_in`).

**Killed only by unit tests (`--lib`):**
- F20a: `the_bytes_are_pinned`, `unreachable_rows_are_written`.
- F22b: `unreachable_rows_are_written`.
- R-QUAD: `the_scan_of_a_typedef_chain_is_linear`, `a_chain_at_the_depth_limit_is_linear`.
- R-BUDGET: the test build fails on the compile-time assertion in `the_scan_has_a_bound_of_its_own`.

**Not viable:** X10 (the match is exhaustive).

**X13 and X03:**
- **X13:** it survives alone, also on `--lib`, and changes none of the 247 probes. X13 alone cannot give a wrong equal, because case 2 refuses every partial specialisation in any TU that holds K1 sugar, so only the cause changes. The FR3 claim holds: X13 together with SW-M3 and SW-M4 fails `differ/_/typeof-unqual-partial-spec-written-expr-cause`, plus `adv-declref-requires`.
- **X03:** equivalent. Nothing changes over the 247 probes.

**Survived, as in round 2:** X09, X02′, Y05, Y06, Y08–Y16d, Y17–Y24, Y32, Y33, Y36, Y45.

**Survived, my own mutants** (each is a finding):
- D2: a wrong equal through m2 (SF-2).
- D5 and D8: no wrong answer found (SF-3).
- D6: case 1 only.
- D9: equivalent in effect (Notes).

### Q6: regressions at head, clean tree

All pass. `slip_digest --lib` passed 372 with no flaky failure.

| target | wall time |
|---|---|
| `slip_digest --lib` | 67 s |
| `--test indeterminate` | 3.6 s |
| `--test tables` | 1.5 s |
| `--test differ` | 12.6 s |
| `--test equal` | 2.4 s |
| `--test owned_lists` | 2.4 s |
| `slip_cli --test pitfalls` (21 passed) | 44 s |

### Kiln findings

- **K1 (open; fixed on Kiln main by WP-3735, not at the pin).** Repro:
  ```cpp
  static_assert(__is_same(__typeof_unqual__(_Atomic int), int));
  ```
  clang passes it; Kiln reads `_Atomic int`.
- **K8 (new request; moot once WP-3735 is pinned).** Keep the written expression of a non-dependent `_BitInt` width, a `vector_size` or `ext_vector_type` size, and an `address_space` number, as `ConstantArray` keeps its size. Repro:
  ```cpp
  _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) v;  // clang _BitInt(9); Kiln _BitInt(8), no written width
  typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
  __attribute__((address_space(1 + __is_same(__typeof_unqual__(_Atomic int), int)))) int *p;
  ```
- **K2:** open, and it matches clang.
- **K3:** matches clang 19 in redeclaration and partial-specialisation matching (`cpp/k3a.cpp`, `cpp/k3b.cpp`). It is low priority.
- **K4, K5:** open (r33, r29).
- **K6:** the panic remains. Repro:
  ```cpp
  template <class... Ts> auto g(Ts... ts) -> decltype(ts...[0]);
  ```
- **K7:** request unchanged.

### Cleanup

- The worktree is back at `da0acf3f`. `git status --short` is empty, and no `zz_` directories are left.
- `/build/slip-helper/zz-106d` is removed.
- The new probes are under `d/`: `probes/`, `probes2/` through `probes6/`, `probes_h/` and `cpp/`.
- The logs are in `d/logs/` (`probes_headall.summ`, `probes_mut_*.summ`, `timing_{head,main}.summary`) and `d/mut/` (`run1.out`, `run_lib.out`, `X13combo.log`).