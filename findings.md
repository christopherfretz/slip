**WP-186 fix round 2 re-check (head `02a2f4b0`, worktree `rev-186c`)**

## Verdict
**Do not merge as trusted base yet.** Fix round 2's own items (W6, W7, W8, SF1–SF5, N-a) are closed as classes, and every regression target passes. But I found one wrong answer that predates FR2: `sizeof`/`alignof` through Kiln's fold. A second wrong answer needs a ruling on who checks it.

## Wrong answers

**WA1 (must-fix, from before FR2): `sizeof`/`alignof` folded to 0 or 1.**
- `can_safely_try_fold` never looks at the type operand of a `sizeof`/`alignof` expression.
- `Oven::try_fold` with `ReadOnlyBridge`, whose `ensure_layout` returns only the cached layouts, then gives:
  - `sizeof` 0 for a record whose layout is not cached, for `_BitInt(N)` of any width, for `_BitInt(8)[3]` and for a vector type;
  - `alignof` 1 for an uncached record and for `_BitInt(65)`.
- Reproduction (probe d06), target x86_64-unknown-linux-gnu:
  ```cpp
  struct S { int a; int b; };  int f() { if (sizeof(S) == 8) return 1; return 2; }
  struct W { long a; char c; }; int k() { return alignof(W) == 8 ? 1 : 2; }
  int n() { if (sizeof(_BitInt(8)) == 1) return 1; return 2; }
  ```
- **Checker:** `decided(false)` is **Proved** for all three, and `decided(true)` is `Finding(ValueMismatch)`.
  - It is still wrong with a global `T tglob;`.
  - It is right only when Sema has already computed the layout, as with `constexpr int us = sizeof(U);`.
  - `constant(0)` is also Proved on `sizeof(_BitInt(8))` and on a struct with bit-fields.
  - At widths 129–256, `sizeof(_BitInt(N)) == 24` is Proved `decided(false)`.
- **Clang:** sizeof(S) is 8, alignof(W) is 8, sizeof(_BitInt(8)) is 1, so all three conditions are true. This is in `cpp/zz_sizeof_rec_x86.cpp`, `zz_sizeof.cpp` and `zz_i128.cpp`; `_BitInt(129)` is size 24, align 8.
- Kiln's Sema is right here: `static_assert(sizeof(_BitInt(8)) == 0)` fails with "1 == 0".
- The differential cannot see this: both its columns go through the same Oven, and the structural path has no `sizeof`.
- **Fix:** keep these expressions away from Kiln's fold unless the operand's type is a builtin scalar or a pointer (or an array of one), or its layout is in `ast.layouts`. Or take the constant Sema computed. Kiln request K-new1 is below.

**WA2 (needs a ruling, from before FR2): the kept operand's type is not checked against the expression it replaces.**
- Probe d02 (with `constexpr bool K = true; int x5 = 5;`). All five are Proved:
  - `int r = K && x5;` with `neutral(And)` on `K`;
  - `!K || x5` with `neutral(Or)`;
  - `long long r = K ? -1 : 1u;` with `decided(true)`;
  - `auto r = K ? 1 : 2.5;` with `decided(true)`;
  - `sizeof(K ? 'a' : 1)` with `decided(true)`.
- Clang (`cpp/zz_kept_type.cpp`), value before the edit vs after:

  | Case | Before | After |
  |---|---|---|
  | `int r = K && x5` | 1 | 5 |
  | `long long r = K ? -1 : 1u` | 4294967295 | -1 |
  | `auto r = K ? 1 : 2.5` (returns `r / 2`) | 0.5 | 0 |
  | `sizeof(K ? 'a' : 1)` | 4 | 1 |

- Design doc 08 §7.3 rule 1 says the claim justifies only the dropped extents. A cast written around the copy counts as new code.
- So this is safe only if slip_verify's site check (§9.2 rule 5, the edge conversion) rejects a copy whose type differs from the parent it replaces. That check is outside this unit, so I did not confirm it.
- **The coordinator should rule:** either confirm that check exists and has a test, or add "kept operand type equals parent type" to §11.5 and the checker.

## Must-fix
- WA1.
- WA2, unless the downstream check is confirmed.

## Should-fix
- **X5 survives (test gap).** With the inline and anonymous child scopes removed from `scope_set`, no test fails.
  - Behaviour still fails closed under X5: matching needs `ast.first(callee)` to equal the unique function lookup found, so no wrong match is possible.
  - But the §11.3 rule that inline namespaces count has no test. Add `namespace a { inline namespace v1 { bool on(long); } bool on(int); }`, which must give `AmbiguousRootCallee`.
- **Misleading message.** The orphan cast Kiln makes is refused with "claim place is inside a template (not reached…)" even in non-template code. It needs its own message.

## Notes
- **X6 survives, but is equivalent.** Not counting explicit using-directives changes nothing, because the backstop scan also marks a `UsingDirective` in scope as ambiguous.
- **O3 survives, equivalent as the implementer argued.** A member of an unnamed namespace has internal linkage, so SF2 refuses it. Probe d03 confirms this, including a class member reached through a typedef.
- **Folding UB in a callee.** For `constexpr E1 mk(int v) { return static_cast<E1>(v); }`, `decided` on `mk(5) == 5` gives `NotProved(SideEffect)` for true but `Finding(ValueMismatch)` for false. It is never Proved. Kiln folds the UB inside the callee (K-new3).
- **N-b is still open and fails closed.** For `enum : bool`, root value `Bool(true)` is rejected while `Signed(1)` is accepted.
- **Float to enum.** `static_cast<E3>(4.0)` is NotEvaluable. Clang accepts it with no diagnostic.
- **Roots across a parameter conversion.** Roots are matched on argument values after parameter conversion, so `on(bool)` called as `on(7)` matches `B(true)`. Contradictory roots that differ only across such a conversion are not detected. This fails closed.
- **Coverage losses, all fail closed:**
  - an operand under Kiln's orphan cast;
  - a root returning a reference, used on the left of `==`;
  - `D::on` found only through a base class;
  - calls through a function pointer;
  - a namespace alias in a root;
  - expressions inside template arguments in non-template code (FR1 probe q09h).
- **Flaky test.** `records::tests::counterfactual_oracle_*` failed during the nW1, O5 and W8c mutant runs, each time alongside a claims-test kill. The baseline `--lib` run passed with 363 tests.

## FR1 re-check items
| Item | Status | Evidence |
|---|---|---|
| W6 | Closed | q06/q08 are NotEvaluable; the 128-bit control is still Proved |
| W7 | Closed | q09a–g are all refused |
| W8 | Closed | q03a gives `AmbiguousRootCallee` (count 4) |
| SF1 | Closed | q02a2 gives `Finding(InvalidRootValue)`; q07 `static_cast<E0>(5)` is NotEvaluable |
| SF2 | Closed | |
| SF3 | Closed | Its test kills mutants nM1 and SF3 |
| SF4 | Closed | Pinned and logged; the counts reproduce as 4 and 79 |
| SF5 | Closed | O1, O5, O6, O7 and nW5 are each killed by their own test |
| N-a | Closed | Only side B of `spelling-fp-round` is refused, and the message names `FENV_ROUND` |
| N-b | Open | Note above |

All 30 FR1 probes ran green: p01–p20 and q01–q10. The FR1 reviewer's own differential copy, `zz_diff`, still logs 8 `kiln_only`, because it builds its `ClaimUnit` without the preprocessor record. The real test logs 4.

## Answers
**Q1. W6, W7 and W8 are closed as classes.**
- **W6:**
  - widths 129, 160, 192, 255 and 256 through ten operators and the conversions are NotEvaluable (except `sizeof`, which is WA1);
  - `__int128` at its limits and shifts at and past the width are correct, or NotEvaluable/NotProved for overflow and UB;
  - wide values from an NTTP, a constexpr variable, a macro, an enumerator, or `_BitInt(129)` shifted into the sign bit all match clang;
  - a wide root argument is not a root, and a wide root return is NotEvaluable.
- **W7:** every context the brief named is refused, plus about 15 more, including CTAD, fold expressions, a template template parameter default and `[[assume]]`. The reach set really is positive: an unlisted context gives NotReached. Mutants X1 and W7 confirm both layers are tested.
- **W8:** no shape matched a root to the wrong function.
  - Covered: using-declarations, inline namespaces, `extern "C"` in two namespaces, a function plus a function template, hidden friends, ADL-only functions, default arguments, aliases, and static vs non-static members.
  - Clang (`cpp/zz_w8.cpp`) confirms the Proved cases: w89=2, w84c=1, w87=1, w83b=1, w82d=2.

**Q2. SF1's enum value range is right.** Probe c-series and `cpp/zz_enum_range.cpp`, where clang's error messages give the ranges.
- Checked:
  - unscoped enums with no fixed type;
  - negative enumerators;
  - the bit-width rule;
  - scoped and fixed enums (EU8 with 300 gives 44);
  - typedef and `using` aliases;
  - `H<5>::E`;
  - the empty enum;
  - `enum : bool`;
  - enum-to-enum conversions.
- In range is Proved; out of range is never Proved.
- `enum : bool`: `static_cast<EB>(2) == T` is true, which matches clang both in a constant expression and at run time (`cpp/zz_enum_bool.cpp`).
- Root values: the ranges for E3, N2, TE, UE, H<5>::E, Big and Sc are all right.

**Q3. The one-sided counts.**
- The classes are 39 reference bindings, 34 `_BitInt` (30 typed plus 4 with a `_BitInt` operand below) and 6 enum conversions.
- I sampled 7, 7 and 3 of them in `cpp/zz_q3.cpp`. Every value matches clang: the static_asserts pass on x86_64, and the run time prints `r1=2 r2=3 r3=3 le1=2 th=1 bw=1 bw2=1 bl=0 use=10`.
- None rests on Kiln declining for a soundness reason:
  - reference bindings are glvalues Kiln does not fold;
  - `_BitInt` and the enum casts are withheld by Slip's own precondition.
- The 4 `kiln_only` are all side B of `spelling-fp-round` (1.0/3.0 under an active `FENV_ROUND FE_UPWARD`). Refusing them is right, and the message is accurate.

**Q4. Confirmed by dump (probes c09 and d04), with a correction.**
- Kiln makes the orphan `LValueToRValue` cast (no parent) on every lvalue operand of a binary operator, left and right. In `kb < kc` there is one on each, so it is not only the left operand.
- It is not made for unary operators, `?:`, call arguments or `+=`.
- Kiln also leaves an orphan `UnresolvedLookupExpr` for the callee name in `on(kb)`.
- A claim on such an operand is only ever refused (NotReached), because the place takes the worst outcome over all its expressions. It can never be Proved.

**Q5. Mutants:** see the table below.

**Q6. All regressions pass:**

| Target | Result |
|---|---|
| `slip_digest --lib` | 363 passed, 4 ignored |
| `slip_digest --test claims` | 66 passed |
| `slip_digest --test fold_differential` | 9 passed |
| `slip_model --test claims` | 6 passed |
| `slip_model --test declared` | 33 passed |
| `slip_model --test formats` | 48 passed |
| `slip_verify --test claims` | 2 passed |

The flaky test did not fail in the baseline run.

## Mutation table
Each mutant ran against `--lib --test claims`, plus `fold_differential` where marked, and was reverted with `git checkout`.

| Mutant | Result |
|---|---|
| M2, R1, R2, R3, K1, E1, nW1, nW3, nW3v, nW4, nW5, nM1, O1, O2, O4, O5, O6, O7, O8 | killed |
| W6 (+FD), W6a, W6b, W7, W7b, W7c, W8, W8b, W8c, SF1, SF1b, SF2, SF3, N-a (+FD), N-a2 | killed |
| O3 | SURVIVED (equivalent to SF2; I agree) |
| X1 templated walk feeds the positive set | killed |
| X2 enum range taken from the underlying type (+FD) | killed |
| X3 signed enum range off by one | killed |
| X4 unsigned enum range one bit too wide | killed |
| X5 lookup without inline/anonymous child scopes | **SURVIVED** (should-fix: test gap) |
| X6 explicit using-directives not counted | SURVIVED (masked by the backstop scan) |
| X7 W6 kept only for casts (+FD) | killed |
| X8 contradictory roots compared only by spelling | killed |

Of the round's 35 mutants, 34 are killed and O3 survives. All the FR1 survivors are killed now: M2, nW5, O1, O5, O6 and O7. Every kill is by a non-`zz` test.

## Kiln findings
- **K-new1.** `try_fold` gives `sizeof` 0 and `alignof` 1 instead of declining when no layout is available or the type is unsupported. It should return `None`. Reproduction: `struct S{int a;int b;}; int f(){ return sizeof(S)==8; }`, folding `sizeof(S)` through a bridge whose `ensure_layout` returns only `ast.layouts`. The same happens for `sizeof(_BitInt(8))`, `alignof(_BitInt(65))` and a vector type.
- **K-new2.** Kiln leaves parentless duplicates: an `LValueToRValue` cast on each lvalue operand of a binary operator, and an `UnresolvedLookupExpr` for the callee name. Reproduction: `int kb = 5; int f(){ return kb < 0; } bool on(int); int g(){ return on(kb); }`. Dump excerpt from d04: `e7 ImplicitCastExpr LValueToRValue kb parents=None`, `e13 UnresolvedLookupExpr on parents=None`.
- **K-new3.** Kiln folds UB inside a constexpr callee instead of declining. Reproduction: `enum E1 { a, b }; constexpr E1 mk(int v){ return static_cast<E1>(v); } int f(){ return mk(5) == 5; }`. Kiln's fold is accepted; clang rejects `static_cast<E1>(5)` in a constant expression.
- **K1–K5 from the FR1 re-check are still open.** K1 and K2 still reproduce (FR1 probes p15/p20), at `compile.rs:4608` and `:6601`.

## Housekeeping
- Probes are copied to `/Volumes/AgentWork/slip-helper/.build/review-186/c/probes/` (my `zz_rev186c.rs` and `zz_rev186c2.rs`, plus the FR1 probes I re-ran) and their originals in the worktree are deleted.
- The clang programs are in `/Volumes/AgentWork/slip-helper/.build/review-186/c/cpp/`.
- The mutation scripts and log (`muts4.py`, `run4.py`, `run4.log`) are in `/Volumes/AgentWork/slip-helper/.build/review-186/c/mut/`.
- `/build/slip-helper/zz-186c` is removed, and `git status --short` in the worktree is empty.