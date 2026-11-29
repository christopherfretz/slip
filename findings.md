**Verdict: do not merge as trusted base.** Two new wrong answers give a false `Proved` that clang contradicts: W6 (`_BitInt` wider than 128 bits) and W7 (templated code inside types). A third, W8, is a false `Proved` if a root name means what C++ lookup finds; that needs a ruling on spec §11.3. The fix round does close every first-review item for the shapes that were reported.

Writing `findings.md` was refused, so the whole text is here. The worktree is clean and the private test root is removed.

- **Scope:** fix commit `597baf53` (parent `7584d747`), on head `02d2aab9`, which holds main `96ffa2ad`.
- **Clang:** clang 19.1 on this aarch64 host. The `_BitInt` > 128 cases are checked with `-target x86_64-unknown-linux-gnu`.
- **Artefacts in `/Volumes/AgentWork/slip-helper/.build/review-186/b/`:**
  - probes: `probes/zz_probe.rs` (p01–p20), `probes/zz_probe2.rs` (q01–q10), `probes/zz_diff.rs` (the differential with per-case logging);
  - clang programs: `cpp/`;
  - logs: `probe*.log`, `diff.log`, `m1.log`, `reg_*.log`, `mut/run2.log`, `o1_*.log`.

## Wrong answers

### W6. `_BitInt` wider than 128 bits is evaluated modulo 2^128

**Where:**
- `crates/slip_digest/src/claims/repr.rs:134` (`mask_bits`) and `repr.rs:144` (`sign_extend`) return the bits unchanged when `width >= 128`.
- They are used by the structural `IntegralCast` (`eval.rs:739`), unary `-` (`eval.rs:813`), `~` (`eval.rs:846`) and the comparisons.
- `can_safely_try_fold` (`mod.rs:1117-1123`) sends every `_BitInt` node to the structural path, so Kiln never sees these.

**Probe** (q06; q08 shows which side computed each node):
```cpp
int f1() { if ((unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
int f2() { if ((_BitInt(130))(unsigned __int128)-1 < 0) return 1; return 2; }
int f3() { if (~(unsigned _BitInt(200))0 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
int f4() { if (-(unsigned _BitInt(200))1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }
```

**What the checker does:**
- `decided(true)` is `Proved` for all four conditions.
- `constant(true)` is `Proved` on f1's condition.
- It is also `Proved` under a root override.
- q08 shows `kiln=None structural=Ok(Bool(true))`, and `(unsigned _BitInt(200))-1` comes out as `Int{width:200, bits:2^128-1}`.

**Clang** (`cpp/zz_bitint_x86.cpp`):
- `static_assert(!(c))` passes for c1–c4: all four conditions are false.
- `f1` compiles to `ret i32 2`.
- Control: `(_BitInt(128))(unsigned __int128)-1 < 0` is true, and the checker agrees.

**Fix:**
- Return `NotEvaluable` for any integer wider than 128 bits:
  - in `int_type_layout`, or at every structural use of it;
  - in `const_value_to_eval`;
  - in `assumed_to_eval_checked`;
  - for `IntegerLiteral` and casts to `_BitInt(N)` with N > 128.
- Add `debug_assert!(width <= 128)` to `mask_bits` and `sign_extend`.
- Add tests for cast, `-`, `~`, compare and `+` at widths 129, 130 and 200, with 128 as the control.

### W7. Templated expressions inside types are not treated as templated (W1's class, open again)

**Where:** `is_place_in_template` (`mod.rs:353`) refuses a place only if one of its expressions is in `templated_exprs` or carries TYPE/VALUE/INSTANTIATION dependence bits.
- `templated_exprs` is built by walking the bodies and initialisers of templated decls (`mod.rs:~600-700`, and `index_stmt_exprs` / `index_expr_tree` at `mod.rs:1188`).
- That walk never enters expressions held inside types:
  - template arguments;
  - array bounds;
  - `decltype`;
  - `noexcept` specifiers;
  - alias-template targets;
  - default template arguments;
  - base specifiers.
- The non-dependent operand `K` of a dependent `&&` has no dependence bits of its own, so its place passes.

**Probe** (q09). Shared setup:
```cpp
struct X { int v; constexpr operator int() const { return v; } };
struct A { static constexpr X value{1}; };
struct Bq { static constexpr bool value = true; };
constexpr bool K = true;
template <int N> struct P { static constexpr int v = N; };
/* one of the contexts below */
constexpr int operator&&(X, bool) { return 42; }  // found by ADL at instantiation
```
The claim is `neutral(And)` on `K`, meaning `T::value && K` may be replaced by `T::value`.

| Context | Checker | Clang result (before the edit / after) |
|---|---|---|
| Alias template `template<class T> using Sel = P<(T::value && K)>;` | **Proved** | `Sel<A>::v` 42 / 1 |
| Default template argument `template<class T, int N = (T::value && K)> int dt()` | **Proved** | `dt<A>()` 42 / 1 |
| `noexcept(T::value && K)` | **Proved** | only instantiated with `Bq` |
| Base specifier `struct D : P<(T::value && K)>` | **Proved** | `D<A>::v` 42 / 1 |
| Array bound in a class template | **Proved** (`decided` on the same operand is refused) | 1 / 1 |
| `P<(T::value && K)>::v` inside a function-template **body** | **Proved** | `fb<A>()` 42 / 1 |
| Trailing return type `-> P<(T::value && K)>` | refused (overloaded operator seen) | |
| Non-template control | refused | correct |

The clang program is `cpp/zz_w1ctx.cpp`. It prints `alias=42 dta=42 base=42 fb=42` before the edit and `1 1 1 1` after it (`-DAFTER`).

**Fix:**
- Fail closed: a place is checkable only if every expression at it was reached by the walk of a non-template decl. Keep a positive `non_template_exprs` set instead of relying on absence from `templated_exprs`.
- Also refuse when any ancestor on `expr_parent`, up to the claim operator, carries dependence bits.
- Add these contexts as tests.

### W8. A root name is resolved by the declaring namespace, not by C++ qualified lookup

**Where:** `canonical_function_counts` (`roots.rs:28`) and the matching in `find_root_sites` (`roots.rs:186-212`) key on `qualified_decl_name(first_callee)`.

**Probe** (q03a):
```cpp
namespace a { bool on(int); }
namespace b { using a::on; bool on(long); }
int f() { if (b::on(7)) return 1; return 2; }
int g() { if (b::on(7L)) return 1; return 2; }
```
- The root is `"b::on"(7) = true`.
- The `b::on(7L)` site, which calls `b::on(long)`, is `Proved` as `decided(true)`.
- The site the root names, `b::on(7)`, gives `AssumedSiteNotARoot`.

**Clang** (`cpp/zz_using.cpp`): with `a::on(int)` returning true and `b::on(long)` returning false, `b::on(7)` is 1, so the root holds. But `g()` returns 2, so the proved `decided(true)` is false.

**Spec:** §11.3 says "exactly one canonical `FunctionDecl` of that qualified name". Qualified lookup of `b::on` finds two functions, so the fail-closed reading is that the root is ambiguous. The coordinator should rule.

**Fix:** count every function that qualified lookup of the spelled name finds (using-declarations, inline namespaces, using-directives), or key roots by signature.

## Must-fix

None beyond the wrong answers.

## Should-fix

- **SF1. Enum root values outside the enumeration's value range are accepted.**
  - `assumed_to_eval_checked` checks an enum value against its underlying type only.
  - So `Signed(5)` for `enum E { Lo, Hi }` (value range [0, 1]) is `Proved` (q02a2).
  - Clang rejects `static_cast<E>(5)` in a constant expression ("outside the valid range of values [0, 1]").
  - Fix: for an unscoped enum with no fixed underlying type, refuse values outside its value range.
- **SF2. `static` (internal-linkage) callees are not refused, unlike anonymous-namespace ones** (`roots.rs:104`, `:201`).
  - There is no cross-TU check that the name means one function.
  - Fix: refuse all internal-linkage callees, or qualify the root by TU.
- **SF3. The `ConstStore` is not reset after a caught panic** (`mod.rs:300-327`).
  - `AssertUnwindSafe` covers a closure that borrows `&mut self.oven` and `&mut self.consts`; only the Oven is replaced.
  - A panic part-way through interning could leave the store's pools and hash table inconsistent.
  - Values are compared only after conversion by `const_value_to_eval`, and I found no wrong answer from this.
  - Fix: snapshot the store before `try_fold` and restore it on unwind, or re-clone it from the unit.
- **SF4. The differential does not bound or log `checker_only` (77) or `kiln_only` (8).**
  - W6 lives exactly in `checker_only`: values only the structural path computed.
  - Fix: log each such node and pin both counts.
  - The structural column reads constants that Kiln computed (`VarEval` values, enumerator values, literals). It is independent of Kiln's operator evaluation only; the test's documentation should say so.
- **SF5. Test gaps shown by surviving mutants:**
  - **O5:** the landed-place template check is untested.
  - **O6:** the assumed-site template check is untested. It is masked, because `find_root_sites` skips templated calls anyway.
  - **O7:** the dependence-bits half of `is_place_in_template` is untested.
  - **O1:** the enumerator coercion (`eval.rs:618-630`) is untested. Removing it changes none of my q02/q07 outcomes, so it may not be observable today. Add a unit test or drop it.
  - **nW5:** neon's W5 mutant on `effects.rs` alone survives, because the mode-independence scan also refuses `StmtExpr` (q10). Two layers are fine, but each needs its own test.

## Notes

- **N-a. Wrong refusal message.** All 8 `kiln_only` cases come from `differ/_/spelling-fp-round`.
  - Side B (`FENV_ROUND FE_UPWARD`) is refused, which is correct.
  - Side A has no active FP pragma. It is refused because the text fallback (`unit_has_fp_pragma_in_source`, `mod.rs:428-436`) sees `FENV_ROUND` inside an inactive `#ifdef`.
  - The message wrongly says "FENV_ACCESS ON". This fails closed. Fix the message, and consider using the preprocessor record instead of the text.
- **N-b. Inconsistent `enum : bool` roots.** `enum E : bool` accepts `Signed(1)` as a root value but rejects `Bool(true)` (q02a6/a7). This fails closed.
- **N-c. FP:**
  - `-mfpmath=387` is rejected by Kiln's driver, so it fails closed.
  - With clang on x86_64, `__FLT_EVAL_METHOD__` is 2 with `-mfpmath=387 -mno-sse` and 0 by default; i386 gives 2.
  - `FENV_ROUND FE_DYNAMIC` is `Proved`. That matches clang 19, which ignores the pragma with a warning and gives 1.
  - FP contraction cannot be observed with constant operands (clang gives 1 at -O0 and -O2).
- **N-d. `StmtExpr` positions.**
  - A `StmtExpr` in a default argument or an NSDMI is a Kiln parse error. Clang rejects both too, so this is correct.
  - `S<({ 1; })>` is accepted and `Proved`, which is correct: it is compile-time only.
- **N-e. A probably flaky lib test.** `records::tests::counterfactual_oracle_toggles_beyond_16` failed once during the M2 mutant run. It passed at baseline (361/361) and in a rerun under the same mutant. It is unrelated to claims.
- **N-f. Panic-hook noise.** A caught Kiln panic still prints "thread 'kiln' panicked at …" through the panic hook. Harmless, but noise.

## The brief's questions

**Q1. Is every W closed?**
- p01–p20 all behave as fixed:
  - p01 `decided(true)` is `Proved`, which is correct;
  - p02 matches only `other::nsOn`;
  - p06 and p08 are refused;
  - p18a–d are refused or `Ambiguous`;
  - p19 gives four mode-dependent results.
- **W1:** refused in every context the brief named:
  - members of a class template, dependent or not;
  - a lambda inside a template;
  - a variable-template initialiser;
  - `if constexpr`;
  - a friend defined in a class template;
  - a local class;
  - a default argument or NSDMI in a template;
  - an abbreviated template.

  Non-template uses are `Proved`, which is correct. The class is open again as W7.
- **W2:** correct for:
  - enum and reference roots (a volatile one is refused);
  - `-flag()`, `~flag()` and `flag()+1`;
  - scoped `uchar` enum 300 (Finding) and 200 (`Proved`);
  - -1 for an unsigned enum (Finding);
  - a class-type root (`InvalidRootValue`);
  - a conversion operator as root (`AssumedSiteNotARoot`);
  - a root as an argument.

  The enum value range is SF1.
- **W3:** correct for:
  - a function plus a function template (`Ambiguous`);
  - extern "C" in two namespaces (canonicalised);
  - a friend plus a namespace declaration;
  - a block-scope redeclaration (fails closed);
  - virtual calls through `this`, `h.m`, `(*p)` and a reference cast (refused);
  - a local object or a by-value parameter (`Proved`, which is correct).

  Open: W8 and SF2.
- **W4:** refused:
  - `float_control(except,on)`, at file and block scope;
  - `fp exceptions(maytrap)`;
  - the flags `-ffp-model=strict`, `-ffp-exception-behavior=maytrap`, `-frounding-math` and `-ffp-eval-method=extended`;
  - an FP root argument under FENV_ACCESS ON.

  A pragma after the place is `Proved`, which is correct.
- **W5:**
  - a `StmtExpr` in a lambda body inside `do` is `Proved`, which is correct;
  - a `StmtExpr` in a template argument is `Proved`, which is correct;
  - a dropped `||` operand containing a `StmtExpr` is refused;
  - constant and decided claims over a `StmtExpr` are refused (q10).
- **New:** W6.

**Q2. The 77 `checker_only` and 8 `kiln_only` cases.**
- **A. Reference binding, 39 cases:** `ExprWithCleanups` / `MaterializeTemporaryExpr` that bind a reference, such as `const int &r = 1;`, `constexpr const int &r = k + 1;`, and the NSDMI. Kiln declines because the node is a glvalue bound to a temporary, not a scalar prvalue. This is not a soundness refusal.
- **B. `_BitInt`-typed, 34 cases:** `_BitInt` widths 1, 8, 32, 65, 66, 80 and 200. Kiln declines only because Slip's `can_safely_try_fold` rejects `_BitInt` (the comment there says "unimplemented Oven scalar conversions").
- **C. Builtin-typed with a `_BitInt` subtree, 4 cases:** `(int)CAST(sizeof(make(x)) * 8, 1)`, where `CAST` expands to `((_BitInt(w))(v))`.
- **Clang check:** 12 samples across all three classes, in `cpp/zz_checker_only.cpp`. All 12 `static_assert`s pass on x86_64, plus a run-time check of a non-constexpr reference. Every value is correct; none of the 77 is wider than 128 significant bits, which is why the differential stayed green.
- **The 8 `kiln_only`:** see N-a.

**Q3. `eval.rs` changes.**
- **Unscoped-enum signedness fix** (`eval.rs:610-633`): correct by inspection. My probes f1–f13 and g1–g6 match clang. But its mutant survives (SF5), and it has the same > 128 weakness as W6.
- **Mixed-signedness comparison:** now `NotEvaluable` (`eval.rs:1025-1031`), which is correct.
- **`fp_env_unsafe`:** applied on the Kiln path, on structural FP operations, and through callee and initialiser FP options.
- **Mode scan:** now has a depth limit, `MAX_CALL_DEPTH = 64`, which closes N5.

**Q4. M1 (panics in `try_fold`).**
- **Every `try_fold` covered:** the only `Oven::try_fold` call is `mod.rs:312`, inside `catch_unwind`. All callers go through `kiln_try_fold_raw`: `eval.rs:493`, `check.rs:1086` and `kiln_plain_fold`.
- **Reset after a panic:** the Oven is replaced, with the C++ year restored. The `ConstStore` is not (SF3).
- **`AssertUnwindSafe` covers:** the oven, the consts, `ast`, `sm` and `cxx_year`.
- **Profile:** no `panic = "abort"` anywhere.
  - Slip's `Cargo.toml:79-81` documents `unwind`, and so does `kiln/Cargo.toml:63`.
  - `.cargo/config.toml` holds only an alias.
- **Do the K1/K2 tests reach the real panics?** Yes. `fr1_m1_k1_k2_catch_unwind_no_panic_and_diagnostic` panics at `kiln_oven/src/compile.rs:4608:18` and `:6601:13` (`m1.log`); both are caught as `InternalError`.

**Q5. M2 (the differential).**
- **Assertions:** it asserts `panics`, `internal`, `disagree` and `struct_disagree` are all 0, so it fails on a panic and on any disagreement.
- **Missing includes:** counted separately.
- **My run:**

  | Count | Value |
  |---|---|
  | sides | 8160 |
  | clean | 8145 |
  | both_agree | 33810 |
  | kiln_only | 8 |
  | checker_only | 77 |
  | disagree | 0 |
  | structural_agree | 31233 |
  | structural_only | 71 |

- **Open:** the structural column is only partly independent of Kiln, and the two one-sided counts are not bounded (SF4).

**Q7. Regressions.** All green on `02d2aab9`, with no status-137 exits and no `capped-run` kills.

| Target | Result |
|---|---|
| `slip_digest --lib` | 361 passed, 4 ignored |
| `slip_digest --test claims` | 51 passed |
| `slip_digest --test fold_differential` | 8 passed |
| `slip_model --test claims` | 6 passed |
| `slip_model --test declared` | 33 passed |
| `slip_model --test formats` | 48 passed |
| `slip_verify --test claims` | 2 passed |

## First-review items

| Item | Status |
|---|---|
| W1 | Closed for the reported shapes; the class is open again as W7 |
| W2 | Closed; the enum value range is SF1 |
| W3 | Closed for overloads, templates, virtual calls, anonymous namespace and extern "C"; W8 and SF2 are open |
| W4 | Closed |
| W5 | Closed |
| M1 | Closed; SF3 remains |
| M2 | Closed; SF4 remains |
| S1 | Closed |
| S2 | Closed; SF1 remains |
| S3 | Closed |
| S4 | Closed |
| S5 | Closed (E3–E5 rest on neon's tests; I did not re-run them) |
| N2 | Closed |
| N5 | Closed |
| N6 | Closed |
| N7 | Kept as tests |
| N4 | Neon says fixed; I did not verify it |
| N1, N3 | Not addressed (both were notes) |

## Mutation table

Each mutant was applied alone, run against `cargo test -p slip_digest --lib --test claims`, and reverted with `git checkout`. Patterns and runner are in `mut/muts2.py` and `mut/run2.py`; results in `mut/run2.log`.

| Mutant | Change | Result |
|---|---|---|
| M2 (first review) | `try_fold` replaced by `fold_manifest` | **SURVIVED.** The first run's "kill" was the flaky test in N-e. It is masked by the mode scan, so it is effectively equivalent. |
| R1 (first review) | root arity ignored | killed |
| R2 (first review) | root argument values ignored | killed |
| R3 (first review) | callee matched unqualified | killed |
| K1 (first review) | fold preconditions dropped | killed |
| E1 (first review) | temporary destructor ignored | killed |
| nW1 (neon) | claim-place template check off | killed |
| nW3 (neon) | ambiguity Finding off | killed |
| nW3v (neon) | virtual dispatch accepted as a root | killed |
| nW4 (neon) | `fp_env_unsafe` off | killed |
| nW5 (neon) | `StmtExpr` refusal off, `effects.rs` only | **SURVIVED** (SF5) |
| nM1 (neon) | `catch_unwind` removed | killed |
| O1 (mine) | enumerator coercion removed | **SURVIVED**, and no change in my probes either (SF5) |
| O2 (mine) | unsigned root maximum check off | killed |
| O3 (mine) | anonymous-namespace callee accepted | killed |
| O4 (mine) | FP pragma text fallback off | killed |
| O5 (mine) | landed-place template check off | **SURVIVED** (SF5) |
| O6 (mine) | assumed-site template check off | **SURVIVED** (SF5) |
| O7 (mine) | template check by `templated_exprs` only | **SURVIVED** (SF5) |
| O8 (mine) | template check by dependence bits only | killed |

There are no mutants for W6 or W7, because the code has no guard to remove. Their probes are the tests to add.

## For Kiln (batch with reproductions)

- **K1 (still reproduces). `try_fold` on a class prvalue panics.** It hits `kiln_oven/src/compile.rs:4608:18`.
  ```cpp
  struct T { int x; };
  T t = T();
  ```
  Call the non-manifest `Oven::try_fold` on `T()`, with a bridge whose `ensure_layout` returns only `ast.layouts`. Expected: `None` or a class value, not a panic.
- **K2 (still reproduces). `try_fold` on a member access with no cached layout panics.** It hits `kiln_oven/src/compile.rs:6601:13`.
  ```cpp
  struct T { int x; T(); };
  int g(T& t) { return t.x; }
  ```
  Call `try_fold` on `t.x`, or on the lvalue-to-rvalue cast above it. Expected: `None`, not a panic.
- **K3 and K4 (open from the first review).** Folding under `FENV_ACCESS ON`, and a total, non-manifest trial-evaluation entry point that is safe on `&Ast`.
- **K5 (new feature request). `_BitInt` and vector scalar conversions in the Oven.** Slip's precondition comment (`slip_digest/src/claims/mod.rs:1117-1119`) says they are unimplemented, which is why every `_BitInt` node goes to Slip's structural path, where W6 is. With `_BitInt` support in `try_fold`, including widths over 128, the differential would get a second opinion on these.
- **Note. `try_fold` folds an out-of-range enum cast.** The non-manifest fold gives `true` for `static_cast<E0>(5) == 5`. Clang rejects that cast in a constant expression. The run-time result matches clang, so it is fine for a non-manifest fold, but a manifest fold must reject it.