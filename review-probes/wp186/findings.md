I wrote nothing to `findings.md`; the write was refused, so the full findings are below. The probes, mutation scripts and logs are in `/Volumes/AgentWork/slip-helper/.build/review-186/`, and `git status --short` in the worktree is empty.

# WP-186 (API-D4a) typed-claims checker: review of PR #35 at `21668e85`

I reviewed in the worktree `rev-186`, detached at `ccd755bd`, with Kiln at `040bc36bf`. The probes are in `.build/review-186/probes/`:
- `zz_probe.rs` has probes p01 to p20.
- `zz_diff.rs` is the differential test with logging added.
- `cpp/` has the clang ground-truth programs.

The mutation scripts and their log are in `.build/review-186/mut/`.

Tests passing before any change:

| Test target | Passed |
|---|---|
| `slip_digest --test claims` | 33 of 33 |
| `slip_model --test claims` | 6 |
| `slip_model --test declared` | 33 |
| `slip_model --test formats` | 48 |
| `slip_verify --test claims` | 2 |

## Verdict: do not merge as trusted base yet

The checker does not believe the plan's fields. It does rely on three stand-ins that are not sound:
- the string name of a root callee;
- the outermost node at a root's place;
- one instantiation standing for every instance of a place inside a template.

Those, plus a gap in the statement-expression scan and Kiln folding under `FENV_ACCESS`, give five reproducible false `Proved` results, W1 to W5 below. W1, W2, W3 and W5 must be fixed before merging. W4 needs a refusal in the checker now, or the fix in Kiln.

## Wrong-answer

### W1. A claim in a template is checked against one instantiation only

**Where:** `claims/mod.rs:316` (`resolve_expr_at`). It is used for the claim at `check.rs:85` and for root sites at `check.rs:64`.

**Problem:** a template pattern and all its instantiations share one `BytePlace`. `resolve_expr_at` keeps the outermost candidate, and on a tie the last one in arena order. So exactly one instantiation is evaluated, while the edit applies to every instantiation.

**Probes:**
- **p18a:**
  ```cpp
  struct A { static constexpr bool value = true; };
  struct Bq { static constexpr bool value = false; };
  template<class T> int h() { if (T::value) return 1; return 2; }
  int u() { return h<A>() + h<Bq>(); }
  ```
  - `decided(false)` on the `if` gives **Proved**.
  - `constant(false)` on `T::value` gives **Proved**.
- **p18b:** with the instantiations in the other order, `neutral(And)` on `T::value && y` gives **Proved**. It holds only for the `true` instance.
- **p18c:**
  - The setup: the root is `"isOn"(7)` = true, the code is `if (isOn(T::id))`, and `A::id == 7` while `Bq::id == 8`.
  - The result: `decided(true)` gives **Proved** for the shared place.
  - Why that is wrong: the `Bq` instance calls `isOn(8)`, which nobody assumed.

**clang ground truth** (`cpp/zz_tmpl.cpp`, same at `-O0` and `-O2`):

| Function | Before the edit | After the edit |
|---|---|---|
| `f<Bq>` | 0 | 1 |
| `h<A>` | 1 | 2 |

**Fix:**
- Make `resolve_expr_at` return every node at the place: the pattern and every instantiation, including implicit and explicit specialisations.
- Require the claim to hold in each one. A dependent pattern with no instantiation is NotProved.
- Apply the same rule in `find_root_sites`.
- Simpler interim fix: refuse (NotProved) any claim or root place inside a template.
- Add p18a to p18c as tests.

### W2. The root's assumed value is typed by the outermost node at its place

**Where:**
- `check.rs:64-70` keys the override by `resolve_expr_at(root.place)` and takes `ty` from that node.
- `repr.rs:216-232` (`assumed_to_eval`) masks `Signed`/`Unsigned` to that type's width.

**Problem:** for `if (level(1))`, the outermost node at the call's place is the `ImplicitCastExpr<IntegralToBoolean>`. Its type is `bool`, which has width 1, so `Signed(2)` is masked to 0.

**Probe p01:** `int level(int);`, with the root `"level"(1) = Signed(2)` and the code `if (level(1)) r = 1;`.
- `decided(false)` gives **Proved**.
- `decided(true)` gives a Finding.
- `((level(1)))` no longer resolves at all, which is a separate fragility.

**clang ground truth** (`cpp/zz_bool.cpp`): the branch is taken, because `(bool)2` is `true`.

**Fix:**
1. Key the override by the exact `CallExpr` that `find_root_sites` matched. Carry its `ExprId` in `RootSiteReport` instead of resolving the place again.
2. Build the value from the callee's return type.
3. Let the structural evaluator apply the conversions around the call.
4. Check that the value fits the return type (08 §7.2 rule 6). A value of the wrong kind or out of range is a Finding, never masked.

### W3. A root callee is matched by its qualified name only

**Where:**
- `roots.rs:49`: `a.shape.callee == callee_name`.
- `repr.rs:460` (`qualified_decl_name`): it skips anonymous namespaces and has no signature or template arguments.

**Probe p02:** `"isOn"(7)` matches every one of these:
- `isOn(int)`;
- `isOn(long)` called with `7L`;
- `(anonymous)::isOn(short)`.

Two more patterns show the same problem:
- `"tOn"` matches both `tOn<A>` and `tOn<Bb>`.
- `"Sw::on"` matches both `Sw<int>::on` and `Sw<long>::on`.

`"Base::von"` matches the virtual call `b.von(7)`, whose run-time callee may be an overrider with a different result. A call through a using-declaration resolves to its target, which is correct.

**Probe p18d, end to end:** `bool isOn(int); bool isOn(long);` with only `"isOn"(7) = true` declared. `decided(true)` on `if (isOn(7L))` gives **Proved**.

**Ground truth:** these are distinct functions with independent results.

**Fix:**
- Identify a root by entity: a canonical declaration key with parameter types, template arguments and the anonymous-namespace or TU identity.
- At minimum, when more than one canonical `FunctionDecl` has the spelled name, give a Finding (`AmbiguousRootCallee`).
- A call that dispatches virtually (a non-final virtual function, called unqualified through a reference or pointer) is never a root site.
- Add tests for wrong arguments, an overload, a same-named function in another namespace, and a virtual call. Mutations R1, R2 and R3 all survive today.

### W4. Kiln folds floating point under `#pragma STDC FENV_ACCESS ON`

**Where:** the fold path at `mod.rs:227-237` into `Oven::try_fold`, and the structural float arithmetic in `eval.rs`.

**Probe p08:**
```cpp
#pragma STDC FENV_ACCESS ON
int f() { int r = 0; if (1.0 / 3.0 == 0.3333333333333333) r = 1; return r; }
```
`constant(true)` on the comparison gives **Proved**.

**clang ground truth** (`cpp/zz_fenv.cpp`): after `fesetround(FE_UPWARD)` the comparison is 0, at both `-O0` and `-O2`.

**Fix:**
- In the checker: floating-point operations are NotEvaluable under `FENV_ACCESS ON`, `-frounding-math`, or strict FP exception behaviour.
- In Kiln: see K3 below.

`FENV_ROUND` is only a note. clang 19 ignores it with a warning, and its `-O0` and `-O2` results differ (`cpp/zz_fround.cpp`).

### W5. `do`/`while(false)`: a `break` inside a GNU statement expression is missed

**Where:** `check.rs:985` (`body_has_bound_break_or_continue`). It walks statements only and never goes into the expressions of an `ExprStmt`, a `DeclStmt`, a condition or a `return`.

**Probe p06:**
```cpp
for (...) { do { ({ if (x) break; 0; }); r = 1; } while (false); }
```
`decided(false)` on the `do`, which drops the loop and keeps the body, gives **Proved**. Once the loop is gone, the `break` binds to the enclosing `for`.

**clang ground truth** (`cpp/zz_brk2.cpp`): 10 before the edit, 0 after.

**Fix:**
- Walk every expression in the body for `StmtExpr` and recurse into it, with the same `in_switch` tracking. The alternative is to refuse any body that contains a `StmtExpr`.
- Mirror the same scan in `find_reachable_label_in_stmt` (`check.rs:1041`). That part is defence in depth, since clang rejects a jump into a statement expression.

## Must-fix

### M1. A Kiln panic is held off only by preconditions that check the root's own subtree

**Where:** `mod.rs:590` (`can_safely_try_fold`) and `mod.rs:549` (`ensure_layout`, which returns only the cached `ast.layouts`).

**Problem:** the preconditions look at the root expression's own subtree, not at the bodies of the functions it calls. Kiln compiles those bodies when it folds. Called raw, `Oven::try_fold` panics in the two places described under K1 and K2.

**What I tried:** I could not reach either panic through the checker. Probes p03, p14, p16 and p17 tried:
- callee bodies with local structs, template records, lambdas, unions and bit-fields;
- parenthesised aggregate initialisation;
- `constexpr` variables of class type.

**Why it does not trigger today:** Sema lays out the records in the constexpr bodies it checks, so the cache happens to be filled. Safety rests on that fact about Sema. Mutation K1, which drops the preconditions entirely, survives the whole claims suite.

**Fix:**
1. In the checker, wrap every `try_fold` in `catch_unwind` and map a panic to NotProved plus an internal-error diagnostic. Do not wait for the D4b driver to do it.
2. Have `ensure_layout` compute a layout on demand instead of returning only cached ones.
3. Add a test that runs the checker on the K1 and K2 sources, with a claim that folds into them, and asserts there is no panic.
4. Get Kiln to make `try_fold` total (K1, K2).

### M2. The differential test treats failures as skips and does not check values

**Where:** `tests/fold_differential.rs:144` and `:200` (`fixtures_skipped_errors`).

**Problem 1, skips hide failures:** any `Err` from `parse_with` counts as "skipped", including a panic inside the callback.
- My run with logging (`zz_diff.rs`, `diff2.log`) skipped 2,976 fixtures.
- 2,966 of those were missing include files and the rest were similar errors. None was a panic.
- So only 1,902 fixtures were actually exercised.

**Problem 2, the comparison is circular:** `eval_for_differential` hands off to the same Kiln fold that `kiln_plain_fold` calls. The test establishes only two things:
- the structural fallback never folds where Kiln declines (`checker_only = 0`);
- nothing panics past the preconditions.

It does not establish that any value is right.

**Fix:**
- Fail the test on any callback panic.
- Count missing includes separately, and pass the include paths the Kiln test harness uses.
- Add a real third column: the structural evaluator alone, with the fold path disabled, compared with Kiln's value wherever both give one.

## Should-fix

### S1. The mode-independence scan misses code that runs implicitly

`check_callee_mode_safe` (`eval.rs:647`) scans only `fdata.body` (lines 683 and 701). In probe p19, each of these is reported mode-independent although `__builtin_is_constant_evaluated()` runs inside it:

| Expression | Where `is_constant_evaluated` sits | Kiln fold | Checker |
|---|---|---|---|
| `M().v` | a mem-initialiser | None | not evaluable |
| `N().v` | a default member initialiser | None | not evaluable |
| `pick()` | a default argument | None | not evaluable |
| `viaDtor()` | a local's destructor | `Int 0` | `Ok(Int 0)` |

**Why it is not a wrong answer today:** `try_fold` is non-manifest, which matches run time, and any claim containing a call is a side effect anyway. But the property the spec asks for is not what gets checked, and mutation M2 survives.

**Fix:** also scan:
- mem-initialisers;
- default member initialisers;
- default arguments;
- the destructors of locals, temporaries and members;
- inherited and delegated constructors.

Add p19 as a test.

### S2. Root values are not validated against the callee's type

A `Float` declared for an `int` callee, or `Signed(300)` for an `unsigned char` callee, is silently masked or reinterpreted (08 §7.2 rule 6). This is part of the W2 fix but needs its own tests.

### S3. `eval_comparison` compares mixed signedness wrongly

At `eval.rs:519`, mixed signedness is compared by mathematical value. In C++, `-1 < 1u` is false. Sema inserts the conversions, so the branch is dead in practice, but it gives a wrong answer if an override ever reaches it. It should return NotEvaluable.

### S4. Root matching has no negative tests

Mutations R1, R2 and R3 survive. Add tests for:
- the right callee with the wrong arguments;
- the wrong arity;
- a same-named function in another namespace;
- an overload.

### S5. Most side-effect kinds are untested

Mutations E1, E3, E4 and E5 survive. These checks are mostly defence in depth, since Kiln will not fold effectful expressions, but they are trusted base. Add one test per kind, both in a dropped `neutral` operand and in a dropped `decided` arm.

## Notes

- **N1.** The untaken arm of `?:` is not scanned for labels. Not reachable, since a jump into a statement expression is ill-formed.
- **N2.** The structural `DeclRefExpr` reads `VarEval::Value`. That is safe only because Slip refuses `-fkiln-static-init-facts`. Pin the refusal with a test or an assertion.
- **N3.** Lax reads of `const` variables could misorder with dynamic initialisation through `extern const` in another TU. Contrived.
- **N4.** The structural path is quadratic: it rescans the subtree at every node. Memoise per `ExprId`.
- **N5.** Recursion in the mode scan has no depth limit, so a long call chain grows the stack. Use a worklist.
- **N6.** Excess precision (`FLT_EVAL_METHOD != 0`, x87) is not modelled. Refuse FP on those targets.
- **N7.** Correct behaviour worth keeping as tests:
  - string-literal comparison is NotEvaluable;
  - `~flag()` is NotEvaluable;
  - `if constexpr` and `switch` are refused by shape.

**Checked and correct:**
- **Reads (p05):**
  - non-const, `constinit` and static-local reads are NotEvaluable;
  - `volatile` and `const volatile` reads are refused;
  - a reference to a `constexpr` variable folds correctly.
- **Effects and jumps:**
  - temporary destructors are flagged;
  - labels and `goto`s into the dropped part are caught (p11).
- **`same_value`:**
  - a NaN payload difference is a Finding;
  - `char` vs `signed char`, `bool` vs `int`, and enum vs `int` are all TypeMismatch;
  - a `const volatile` landed variable is NotProved;
  - a local `const int` is Proved.
- **Comparisons (p10):** a fixed-underlying-type enum and `lv() < 0u` are correct.
- **DECL section 3:**
  - float padding is rejected by both the binary and the JSON reader;
  - the empty, callee, reason and ascent checks match between the two;
  - `with_assumptions(...).unwrap_or_else(unreachable!)` is safe, because every check runs before it.
- **DECL section 1:** its encoding is unchanged and section 3 is omitted when empty. I checked this by reading the code; I did not do a byte comparison, though the existing tests pass.

## The package's question: is any outside input believed without recomputing it?

No plan field is believed outright:
- the operator kind comes from the tree (M1 is killed);
- all values are recomputed;
- assumed sites are matched against root sites the checker finds itself (R4 and R5 are killed).

But three things are believed as stand-ins:
1. **The root's string name as the identity of a function (W3).** Several distinct functions match one name.
2. **The outermost node at the root's place as the root (W2).** Nothing checks it is the matched call, and its type is used to read the declared value.
3. **One instantiation for a template place (W1).** The single node `resolve_expr_at` picks is taken to represent every instance.

## Mutation table

| ID | Mutation | Result |
|---|---|---|
| M1 | operator kind taken from the plan | killed: `claim_neutral_holds` |
| M2 | `fold_manifest` instead of `try_fold` | **SURVIVED** |
| M2b | mode check off, plus the manifest fold | killed: `claim_if_consteval_not_folded`, `claim_is_constant_evaluated_not_folded` |
| M3 | side effect in a dropped operand accepted | killed: `claim_side_effect_not_justified` |
| M7b | NotEvaluable treated as Proved | killed: `claim_not_evaluable_is_not_proved` |
| M9 | overloaded `&&` short-circuits | killed: `claim_neutral_user_operator_fails` |
| R1 | root arguments ignored | **SURVIVED** |
| R2 | root argument values ignored | **SURVIVED** |
| R3 | root callee unqualified | **SURVIVED** |
| R4 | assumed site matched by shape only | killed: `claim_decided_holds`, `claim_neutral_holds`, `verify:match_assumed_sites_rejects_non_root_site` |
| R5 | declared value not compared | killed: `verify:validate_claim_rejects_undeclared_and_mismatched_assumptions` |
| K1 | fold preconditions dropped | **SURVIVED** |
| K2 | callee bodies not scanned for mode | killed: `claim_if_consteval_not_folded` |
| E1 | temporary destructor ignored | **SURVIVED** |
| E2 | volatile read ignored | killed: `claim_side_effect_not_justified` |
| E3 | `++`/`--` ignored | **SURVIVED** |
| E4 | assignment ignored | **SURVIVED** |
| E5 | the right-hand side of a short-circuit always skipped | **SURVIVED** |

## For Kiln (batch with reproductions, Kiln `040bc36bf`)

The `try_fold` documentation (`kiln_oven/src/lib.rs:1393-1397`) states no precondition. Both panics happen on a parsed, Sema-clean TU, with a `SemaBridge` whose `ensure_layout` returns only `ast.layouts`.

### K1. `try_fold` on a class prvalue panics

**Location:** `kiln_oven/src/compile.rs:4608`. `rv_inner` hits `unreachable!("rv_inner evaluates a scalar prvalue, not a CXXConstructExpr ...")`, and the same for `CXXTemporaryObjectExpr`.

**Reproduction:**
```cpp
struct T { int x; };
T t = T();
```
Call `try_fold` on the `CXXTemporaryObjectExpr` `T()`, or on the `CXXConstructExpr` that wraps it.

**Expected:** `None`, or a class value. Not a panic.

### K2. `try_fold` on a member access panics when the class has no cached layout

**Location:** `kiln_oven/src/compile.rs:6601`, `unreachable!("a class member access names a static member ...")`. `field_index` returns `None` because the record has no layout.

**Reproductions:**
```cpp
struct T { int x; };
int g(T t) { return t.x; }
```
```cpp
struct T { int x; T(); };
int g(T& t) { return t.x; }
```
Call `try_fold` on the `MemberExpr` `t.x`, or on the lvalue-to-rvalue `ImplicitCastExpr` above it.

**Expected:** `None`. Not a panic.

**Combined source:**
```cpp
struct S { int a; int b; };
struct T { int x; constexpr T() : x(1) {} };
int g() { S s{1, 2}; T t; T u = T(); return s.a + t.x + u.x + S(3, 4).a; }
```
It panics at 4608 on `T()`, and at 6601 on `t.x` and `u.x`.

**Fix asked of Kiln:** make `try_fold` total on any Sema-clean TU. Return `None` for a non-scalar result or a record with no layout, or compute the layout through the bridge. Otherwise, document the preconditions and expose a cheap `can_try_fold(e)` predicate.

### K3. `try_fold` folds floating point under `#pragma STDC FENV_ACCESS ON`

**Reproduction:**
```cpp
#pragma STDC FENV_ACCESS ON
int f() { return 1.0 / 3.0 == 0.3333333333333333; }
```
`try_fold` on the `==` gives `Int 1`. clang does not fold it, and at run time after `fesetround(FE_UPWARD)` it is 0. The same applies under `-frounding-math` and `-ffp-exception-behavior=strict`.

### K4 (the KS6 request, still open). A total, non-manifest trial-evaluation entry point that is safe on `&Ast`

Slip needs an entry point that:
- never panics;
- never changes the Oven's persistent state beyond its caches;
- computes record layouts on demand.

With it, Slip could drop `can_safely_try_fold` and its workaround of using only cached layouts.