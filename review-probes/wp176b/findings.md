The fix round closes WA1, WA2, WA3 and MF1, and SF3 and SF4 are closed too. One wrong answer is left: `DetailedRef.adl` passes on Kiln's ADL set, which Kiln's bug WP-3730 makes too small, and nothing marks it. There are also two test gaps that only my mutants expose. Writing `.build/review-176/b/findings.md` was refused, so the whole text is below.

# WP-176 fix round 1 (`36ae6ce1`, gated at `0fe39c9d`): targeted re-check

Reviewer: Opus, 2026-11-28. Worktree `slip/.worktrees/rev-176b` at `0fe39c9d`.

Files, all under `/Volumes/AgentWork/slip-helper/.build/review-176/b/`:
- Probes: `zz_review176b.rs`, 23 tests (built from `head.rs` and `body.rs`). The worktree copy was deleted by explicit path.
- Clang inputs: `clang/*.cpp`.
- Mutants: `mut/` (`mutants.py`, `run.log`, one log per mutant).
- Logs: `base.log`, `probe2.log`, `kiln.log`, `d1.log`, `w3722.log`, `rename.log`.

**Verdict:**
- No probe I could build shows any order dependence in the new expansion.
- The memo is keyed on the full input.
- One wrong answer is left, outside `written_assoc.rs`: `DetailedRef.adl`.
- Two small test gaps, found only by my mutants.

**Regressions (question 6):**
- `cargo test -p slip_kiln --test written_operators`: 35 passed, 2 ignored (the 3722 test and the cost measure). The first review had 28 passed, 1 ignored; the difference is new tests only.
- `cargo test -p slip_cli --test rename`: 48 passed, the same as the first review. The diff touches nothing under `slip_cli` or `slip_refactor`.

---

## Wrong-answer

### NW1. `DetailedRef.adl` is Kiln's ADL set, too small under WP-3730, and nothing marks it

Where:
- `crates/slip_kiln/src/written.rs:508`: `let adl = table.adl_set(id).map(AssocSet::from_kiln);`
- The field doc at `written.rs:289-291`.
- `spec/landed/edits/WP-176.md` l.36: "copied from Kiln's interned `AdlSet`".

The field and the contract both present this as the associated set. Neither mentions WP-3730.

Probe `zz_d1_detailed_ref_adl_from_kiln_too_small` (fails):
```cpp
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B { struct Inner { operator int() const; }; operator int() const; };
int g(Outer::Inner, Outer);
int operator-(Outer::Inner, Outer);
}
outer_ns::Outer::Inner iv; outer_ns::Outer ov;
int s1 = g(iv, ov);
int s2 = iv - ov;
```
- Kiln compiles this with 0 errors.
- The `g` ref is `(Expr, Adl)` with `adl = Known(ns=[outer_ns], classes=[Inner, Outer])`. It lacks `base_ns` and `B`.
- The walk's own set for `iv - ov` in the same file is correct: `ns=[outer_ns, base_ns], classes=[Inner, Outer, B]`.

Clang: `clang/a3.cpp` and `clang/a1.cpp` have the same shape, with the callee in `base_ns`, which only ADL can find. clang++-19 accepts both and Kiln rejects both, so `base_ns` is associated.

Impact:
- Nothing reads the field yet (grep), but it is public. An R6b check on a named ADL call would read it.
- The ruling that WP-191 gives `Unknown` when Kiln and the walk disagree covers operators, not this field.

Fix, either of:
- compute the set with Slip's own `associated_set_of_exprs_cached` over the call's arguments, and keep Kiln's set only for a debug cross-check;
- make the field `Option<AssocSetResult>` and give `Unknown` when it disagrees with Slip's own set.

At a minimum, say in the field doc and in the contract's "Known limits" that it is Kiln's set, too small under WP-3730, and that WP-191 replaces it.

## Must-fix

None.

## Should-fix

### SF-A. Two WA1-shape mutants that only my probes kill

| mutant | change | PR suite | killed by |
|---|---|---|---|
| M8 | enclosing class marked bases-walked (`written_assoc.rs:686-687`) | survives | only `zz_b3` |
| M3 | member pointer: class `X` added without its bases (`written_assoc.rs:556-564`) | survives | only `zz_b5` |

M8 is the exact WA1 regression for a class that derives from its own enclosing class:
```cpp
struct Outer : bb::B { struct Inner; };
struct Outer::Inner : Outer {};
```
- `set(Inner)` must contain `bb`. Clang agrees: `b3yes.cpp` is accepted.
- It is a single operand, so no operand-order test can catch it.

Fix: add these cases to the suite (from `zz_b3` and `zz_b5`):
- `Outer::Inner : Outer` and `Outer::M<Outer>`, whose sets hold `bb`;
- `int Outer::*` with `Outer : base_ns::B`, whose set holds `base_ns`.

### SF-B. No assertion that a set is not too large

M7 (a member enum's class expanded with its bases) survives the PR suite; only `zz_b6` kills it. A set that is too large is not a wrong answer, but it gives needless refusals. Every negative case I checked against clang is correctly absent today:

| clang input | what it checks | Slip's set |
|---|---|---|
| `b2no` | a nested class does not get its outer-outer class's bases | absent |
| `b3no` | `M<int>` does not get `Outer`'s bases | absent |
| `b6no` | a member enum does not get its class's bases | absent |
| `b7no` | a class-scope closure does not get `S`'s bases | absent |
| `b8no`, `b8no2` | a member class of `W<a::X>` gets neither `a` nor `W`'s bases | absent |
| `b9no` | a base's template arguments are not associated | absent |
| `a7neg` | `S<Holder::M>` does not get `Holder`'s bases | absent |

Fix: add one negative assertion, such as `zz_b6`'s `!set(E).namespaces.contains(base_ns)`.

## Notes

### N-a. A class completed later in the file gets its bases at an earlier use
- `written_assoc.rs:679`, `ast.definition(c)`.
- With `struct in::J; in::J* jp;`, then a use, then `struct in::J : bn::B {};`, `set(J*)` holds `bn`.
- Clang rejects that use (`c3no.cpp`).
- The set is too large, so this is fail-safe. One line in the contract would cover it.

### N-b. Early returns that give no entry at all
These paths return with neither an entry nor `Unknown`:
- `written_ops.rs:914`: type-dependent `CXXOperatorCallExpr`;
- `written_ops.rs:926`: `callee_decl` gives `None`;
- `written_ops.rs:984`: rewritten form whose first callee is not found.

I found no input that reaches them; dependent operators come in as `BinaryOperator` and are yielded. They are not fail-closed, and FR1 did not introduce them. Fix: a `debug_assert!`, and an `Unknown` entry instead of nothing.

### N-c. The memoisation (question 1) does not regress
- The cache is keyed on the canonical `TypeId` (`written_assoc.rs:195-197`; `expand_type_cached` at l.462-515). That is the full input: a type's set depends only on the type and the immutable AST, and the cache lives for one call or one walk.
- Depth is handled correctly:
  - the cached `height` is re-checked against the depth at each hit;
  - `DepthLimit` is never cached;
  - other causes are cached, which is sound because they do not depend on depth.
- Re-entering a type already in progress gives `DepthLimit`, which is `Unknown` and so fail-closed. No finite type I built reaches it: CRTP, `Inner : Outer` and `Base<A::N>` all give `Known`.
- FR1's own WA1 mutant (F-WA1) is killed by the PR test and by 11 probes.

### N-d. Rename reads Kiln's ADL sets (outside WP-176; found by reading, not reproduced)
- `crates/slip_refactor/src/rename/dependent.rs:474` passes `row.adl`, Kiln's per-specialisation set, to `check_adl`.
- Under WP-3730 that set can lack namespaces, so a rename capture check on an instantiation could miss a capture.
- WP-3730's fix in Kiln closes it. This is the coordinator's call.

### N-e. The 3722 test covers a block-scope directive only
- The test uses a `using namespace D;` inside `Y::f`. The first review's `zz_f1` had it at namespace scope; both are the same Kiln defect.
- Fix: add the namespace-scope form to the "Known limits" text, or add a second ignored test.

## First-review items

**WA1: closed.**
- Re-runs: `zz_a1`, `zz_a2`, `zz_a3`, `zz_a7` and `zz_a1w` give correct sets in every permutation, with duplicate operands too. Each probe's operands were also checked one at a time: the union of the singles equals every permutation's result.
- `zz_a1` and `zz_a2` still fail, but only at their walk step: Kiln rejects `iv + ov` and `dv - wv` (WP-3730), so no walk entry exists. Their set assertions pass.
- New attacks, all passing:

| probe | what it attacks |
|---|---|
| `zz_b1` | CRTP cycle, and `A::N : Base<N>` |
| `zz_b2` | three-deep nesting |
| `zz_b3` | a class deriving from its enclosing class, and `M<Outer>` |
| `zz_b4` | function types: parameter, return, nested |
| `zz_b5` | member pointers: `int X::*`, `int X::Inner::*`, `void (X::*)(Inner)`, `int W<a::X>::*` |
| `zz_b6` | member enums: plain, enum class, in a nested class, in `W<a::X>` |
| `zz_b7` | lambda closures at namespace, class and global scope |
| `zz_b8` | a member class of a specialisation |
| `zz_b9` | the walk's cache warmed by `~iv` before `e0 + ov`, `!ov` and `ov + e0` |

**WA2: closed.**

| case | result | why it is right |
|---|---|---|
| `zz_a4` | `Unknown(UninstantiatedSpecialization)` | the ruling |
| `zz_a4b` | passes | — |
| partial specialisation `H<int*>*`, uninstantiated | `Unknown` | fail-closed |
| partial specialisation, instantiated | `Known`, holds `bn` | — |
| explicit specialisation declared, not defined (`H<char>`) | `Known(tn, H)`, no bases | clang rejects the `bn` lookup (`c2no`) |
| the same with an argument (`H<a::X>`) | holds `a` | template arguments are still associated |
| incomplete non-template class | `Known({I}, in)` | correct; see N-a for the completed-later case |
| `extern template` `H<short>*` | `Known`, holds `bn` | Kiln instantiated it |
| `W<int>::N*`, `W<long>::N*` (member class not instantiated) | `Unknown` | clang accepts the ADL (`c4yes`), so `Unknown` is the fail-closed answer |
| `Box<H<int>*>`, any operand order | `Unknown` | — |

**WA3: closed per ruling.**
- `op_using_directive_in_class_with_member_op_kiln_3722` carries `#[ignore = "needs: Kiln WP-3722 (WP-191)"]`.
- Run with `--ignored`, it fails for the right reason ("must record `using namespace D`").
- There is no fallback. See N-e.

**MF1: closed.**
- `fallback_callee` is gone.
- Every `find_kiln_row` site goes through `resolve_row_or_unknown` (`written_ops.rs:1414`). On no row it gives `Unknown("operator/no-kiln-row")`, for all four forms: operator call, rewritten comparison, surrogate call, `co_await`.
- A rewritten form with no call gives the same.
- A built-in operator that has a row gives `Unknown("operator/unexpected-kiln-row")`.
- The `debug_assert!`s are kept, and no guess or default is left in the callers. The no-entry returns are N-b.
- FR1's MF1 mutant (no row gives `Builtin`) is killed by `written_ops::tests::no_kiln_row_fails_closed_all_forms`.

**SF1 and SF2:** moved to WP-191 per ruling. SF1 is documented in "Known limits".

**SF3: closed.** The PR suite now kills R1, R4, R8 and R15. `found_in_all_roles_covered` asserts values (read, not mutated).

**SF4: closed.** `check_walk_agrees_with_kiln` is `#[cfg(test)] pub(crate)` (`written_ops.rs:1785`) and indexed by `Loc`.

## Agreement with clang (`clang++-19 -std=c++20 -fsyntax-only`)

In each "yes" input, the call can only be resolved by ADL into the namespace in question.

| input | clang | Slip's set | Kiln |
|---|---|---|---|
| a1 `iv + ov` | accepts | holds `base_ns` | **rejects** |
| a2 `dv - wv` | accepts | holds `a` | **rejects** |
| a3 `g(fp)`, `fp` a `void(*)(Inner, Outer)` | accepts | holds `base_ns` | **rejects** |
| a7 `sv * hv` | accepts | holds `zb` | **rejects** |
| a7neg `~sv` | rejects | no `zb` | — |
| a4, a4op | accepts | `Unknown`; the walk holds `bn` | accepts |
| b2yes / b2no | accepts / rejects | `b2` present / `b1` absent | accepts |
| b3yes / b3no | accepts / rejects | `bb` present / absent | **rejects b3yes** |
| b4yes `void(*)(P1, Outer)` | accepts | holds `base_ns` | **rejects** |
| b5yes (member pointers) | accepts | holds `base_ns` and `a` | accepts |
| b6yes / b6no | accepts / rejects | holds `Outer` / no `base_ns` | accepts |
| b7yes / b7no | accepts / rejects | holds `S` / no `bb` | accepts |
| b8no, b8no2, b9no | reject | absent | — |
| c1yes (partial specialisation) | accepts | `Unknown` | accepts |
| c2no | rejects | no `bn` | — |
| c3no | rejects | holds `bn` (too large, N-a) | — |
| c4yes | accepts | `Unknown` | accepts |

## Mutations

Each mutant was applied alone and reverted with `git checkout`. Each ran `cargo test -p slip_kiln --test written_operators --test written --test zz_review176b`; F-MF1 also ran `--lib`. Three probes fail before any mutation and are left out of the kill lists: `zz_a1` and `zz_a2` (Kiln rejects the code) and `zz_d1` (NW1).

| # | mutant | PR suite | probes |
|---|---|---|---|
| R1 | inline child namespaces dropped | killed: `assoc_set_inline_child_namespaces_r1` | — |
| R4 | member enum's class dropped | killed: `..._r4` | `zz_b6` |
| R8 | member template's class dropped | killed: `..._r8` | `zz_a7` |
| R15 | dependent operands not overloadable | killed: `dependent_only_operands_walked_r15` | — |
| F-WA1 (FR1's) | operand whose class is already in the set not expanded | killed: `assoc_set_enclosing_and_outer_order_independent_wa1` | 11 probes |
| F-WA2 (FR1's) | `is_uninstantiated_spec` always false | killed: `..._wa2` | `zz_a4`, `zz_c1`, `zz_c4`, `zz_c5` |
| F-MF1 (FR1's) | no row gives `Builtin` | killed: `no_kiln_row_fails_closed_all_forms` | — |
| M1 | enclosing class dropped in `expand_record` | killed: `assoc_set_base_and_enclosing` | `zz_b7` |
| M2 | function type: parameters after the first dropped | killed: `..._wa1` | `zz_a3`, `zz_b4` |
| M3 | member pointer's class added without its bases | **survived** | `zz_b5` |
| M4 | template type argument: class and its namespace only | killed: `assoc_set_dependency_template` | `zz_a4b`, `zz_b1`, `zz_b3` |
| M5 | second distinct operand dropped | killed: `..._wa1` | 13 probes |
| M7 | member enum's class expanded with its bases (too large) | **survived** | `zz_b6` |
| M8 | enclosing class marked as bases-walked | **survived** | `zz_b3` |

## Kiln findings (for kiln-helper; all are WP-3730, new reproductions)

Each is accepted by clang++-19 and rejected by Kiln at pin `040bc36bf` (`kiln.log`).

**K-a. A single argument whose class derives from its own enclosing class.** It does not depend on operand order, so it is worse than K1:
```cpp
namespace bb { struct B {}; }
namespace on { struct Outer : bb::B { struct Inner; template <class T> struct M {}; }; struct Outer::Inner : Outer {}; }
namespace bb { int f(on::Outer::Inner); int g(on::Outer::M<on::Outer>); }
int u = f(on::Outer::Inner{}) + g(on::Outer::M<on::Outer>{});
```
Kiln: `main.cpp:4:9: use of undeclared identifier 'f'`.

**K-b. Named-function ADL through a function-pointer argument:**
```cpp
namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
using FP = void (*)(outer_ns::Outer::Inner, outer_ns::Outer);
namespace base_ns { int g(FP) { return 1; } }
FP fp;
int use_it() { return g(fp); }
```
Kiln: `use of undeclared identifier 'g'`. The nested `void(*)(P1, Outer)` in `b4yes.cpp` fails the same way.

**K-c. Template template argument, then the class:**
```cpp
namespace zb { struct Z {}; }
namespace hn { struct Holder : zb::Z { template <class> struct M {}; }; }
namespace tt { template <template <class> class TT> struct S {}; }
namespace zb { int operator*(tt::S<hn::Holder::M>, hn::Holder) { return 3; } }
tt::S<hn::Holder::M> sv; hn::Holder hv;
int use_it() { return sv * hv; }
```
Kiln: `invalid operands to binary expression`.

**K-d. When the code compiles, Kiln's recorded ADL set is too small** (`zz_d1`, NW1). This is what turns WP-3730 from a rejection into a wrong answer. The per-specialisation `adl` rows that rename reads (N-d) are affected the same way.

`git status --short` in the worktree is empty at the end, apart from `kiln`.