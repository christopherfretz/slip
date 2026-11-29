**Verdict: do not merge WP-189 (PR #45, head `e7b2eb01`) as trusted base yet.** Inside the run it holds: every binding change I built was caught. But there is a class of accepted pairs, not covered by any stated limit, where an instantiation outside the run binds to a different function. In two-view namespaces that class is the normal case. One must-fix, or a ruling that accepts it and documents it. The rest is sound.

## Wrong answers

Every pair below is accepted with `sel` equal and witnessed. Each was compiled both ways with `clang++-19 -std=c++20`. Sources are in `/Volumes/AgentWork/slip-helper/.build/review-189/cxx/`, and the Slip probes are in `zz_review189.rs` there.

**WA1, not covered by any stated limit.** `dep.h` is read-only:
```cpp
namespace legacy { int f(int); }        // a dependency's member of the old root; it never moves
int f(long);
namespace adl { struct S {}; int f(S); }
namespace legacy /* post: acme */ { template <class T> int g(T t) { return f(t); } }
```
- **In the run:** `g(adl::S{})` calls `adl::f(S)` on both sides.
- **Outside the run (`a2.cpp`):** `g(1)` calls `legacy::f(int) [dependency]` before and `::f(long)` after.
- **Why it is accepted:** `legacy::f` gets `scoped` 2 because it is a member of the matched namespace. `::f(long)` gets `scoped` 1, and `hider` is true in the pre image.
- **Variants, same mechanism:**
  - `d.cpp`, a hidden friend witnesses: `g('c')` goes from `legacy::f(int)` to `::f(long)`.
  - `f2.cpp`, rewritten `!=`: `ne(G)` goes from `legacy::operator!=(G,G) [dependency]` to `::operator==(G,G)`, rewritten.
  - With no global `f` at all, `g(1)` stops compiling after the change.
- **Why the limit does not cover it:** note §3.3 says "A mover has `scoped` 2, and so has a function of the destination". `legacy::f` is neither.
  - §8's limit (`spec/verify.md:2980-2991`) names two things: ADL not finding the same overload, and an overload in the moved or destination namespace becoming a better match.
  - Here the old callee came from ordinary lookup at the definition, not ADL, and the new one is global.
  - Any moved header template whose unqualified dependent call found a non-moving `legacy::` function now binds differently for every argument type without ADL.

**WA2, inside the documented limit (note §3.4, "Limit of condition 2").**
- **`b2.cpp`:** `g(adl::D)` goes from `adl::f(B)` to `acme::f(adl::D) [destination, existing]`.
- **`g2.cpp`:** `bg(int[3])` goes from `::begin(T(&)[N])` to `acme::begin(T&) [destination]`.
- These are binding changes by the WP's own question, but they are disclosed. The coordinator should confirm the limit is acceptable for trusted base.

## Must-fix
**MF1.** `scoped` 2 is given to any member of a matched namespace, including read-only, non-moving dependency members (`crates/slip_digest/src/gpat.rs:591-606`, `scoped_of_entity`; read at `crates/slip_verify/src/compare.rs:902`).
- **Proposed fix:** an element in the source namespace whose declaration is read-only, or which still exists unmoved in the image that lacks it, gets `scoped` 1. WA1 then needs `hider` in the post image, has none, and becomes `changed`.
- The destination case (WA2) is left as documented.
- Measure the refusal count in the rung-1 census.
- Or the coordinator rules WA1 into the §8 limit, and the limit's text names it.

## Should-fix
- **SF1, test gap (mutant X8 survives).** Nothing tests `!` on an unparenthesised constraint spine.
  - The negative at `crates/slip_digest/tests/gpat.rs:3405` is `requires (!(T::v && T::w) || true)`. Its root is a `ParenExpr`, so the spine stops before reaching `!`.
  - The case is reachable through a concept definition: `concept C = flag<T> && !(T::v && T::w);`. Clang (`q3_not_concept.cpp`) gives `f(Holder)` = 1 before and 2 after.
  - The unmutated code is correct: `Changed`, checked with a probe. Add this pair as a negative.
- **SF2, test gap (X2 survives).** Nothing tests the Option 2 `Decltype` arm with an enum (`gpat.rs:309`). Add `decltype(enum value)` cases to `gpat.rs:1073`. Clang (`q2_enum.cpp`) shows the user's operator being selected for a `decltype` enum operand.
- **SF3, test gap (X7 survives).**
  - `encode_sel_rows` (`gpat.rs:776-792`) merges the rows of slot 0 and slot 1 without recording the slot.
  - No test has a binary fold whose second operator's rows differ.
  - Add one, and consider writing the slot into each row; a swap of selections across slots is invisible today.
- **SF4, naming.** `spec/verify.md:2980` and `:2991` label the G-pat limit `adl_closed`. That is G-dep's note name, and G-pat emits no such note.
  - Relabel it, or emit a per-key note for accepted G-pat keys, as `adl_closed` does for QTokens.
  - Outside-run rebinding (WA2, and WA1 if ruled in) is otherwise visible only as counts.

## Notes
- **N1.** `hider` uses only the operator's own name (`gpat.rs:381`, `oper_decl_name`): `operator!=`, not the rewrite target. That is correct for hiding, and conservative.
- **N2, the A1b variant (a fold on the spine is admitted) survives.**
  - clang 19 applies fold-expanded constraints (P2963) even at `-std=c++20`, so `requires (Ts::v && ...)` checks each `Ts::v` atomically: "atomic constraint must be of type 'bool' (found 'Box')".
  - So it is not a wrong answer for the modelled compiler. A pre-P2963 compiler would call `operator&&`.
  - Keeping it strict is right; a test would pin it.
- **N3, the brief's premise is false: parentheses do not make a conjunction atomic.** By [temp.constr.normal]/1, the normal form of `(E)` is the normal form of `E`. Clang confirms that a parenthesised class conjunction is not atomic.
  - So X3 (descending through a `ParenExpr` one level down) is a sound relaxation, and its survival is not a finding.
  - Option A is conservative here. The counter-0 assertion near `tests/gpat.rs:3440` pins a choice, not soundness.
- **N4.** M1 as I first wrote it, dropping the ADL-bit and qualifier guard at `gpat.rs:140`, survives: the `!fs.adl()` check further down catches the same nodes. With both dropped (M1b), the named test kills it. This is defence in depth, not a gap.
- **N5.** The Kiln flag issue (K1 below) makes a call to a class member template a G-pat set site, which the design says member lookups never are. `sel` still selects correctly.

## Answers
**Q1.** Every in-run binding change is caught as `Changed`, `DerivedChanged`, or a post-image parse error. Cases:
- int against long (A1, A3);
- a destination overload beating the ADL candidate (B1);
- a using-directive in the dependency's `legacy` (`scoped` 0, refused);
- rewritten `!=`, and `begin` on an array;
- a non-generic lambda, and a generic lambda that is evaluated;
- default arguments;
- a requires-clause that chooses the overload, and one satisfied both ways;
- `noexcept`, a `decltype` return type, `if constexpr` with `sizeof`;
- a variable template, a member of a class template, a default template argument.

Outside the run: WA1 (not covered) and WA2 (documented).

**Q2.** Clang rejects every non-class operator declaration: `T*`, `nullptr_t`, reference to array of class, `->*` on pointers, `,` on pointers, `&&` on bools, function reference, member pointer. Each gives "must have at least one parameter of class or enumeration type".
- A typedef of an enum is accepted, and the user operator is selected for typedef, `decltype` and `auto` enum operands.
- Slip admits correctly as `non_overloadable`: `T* != T*`, `== nullptr`, array of class `== T*`, `->*`, comma, `&&`, an alias `Ptr<T>`, `(p)+(n)`.
- The typedef enum, `decltype(enum)`, `auto` enum, `+=` on an enum, `Wrap<EE>::type` and class-with-conversion operands all have Kiln pattern nodes. They take the strict path and never reach the predicate.
- A conversion operator is seen, because only `ImplicitCastExpr` is unwrapped.
- The counter `digest.relax.sites.non_overloadable` counts exactly what is admitted (`relax.rs` `finalize_pending_unit`).

**Q3.**
- These stay strict: parentheses, `!`, a fold, a lambda requires-clause (S6), a nested requirement, `static_assert`, `if constexpr`, a variable template.
- These are admitted: `requires requires (T t) { t; } && T::a`, a concept spine, and a trailing requires-clause on a member of a class template.
- `requires A{} && B{}` without parentheses is ill-formed ("parentheses are required"). In a concept definition it is a conjunction, and a class atomic is an error, so the user `operator&&` is never chosen.
- `((a && b) == true)` and the fold both call the user `operator&&`, and both stay strict.
- `C1<T> && C2<T>` built from concept-ids produces no site.

**Q4.**
- `VerifiedWithResidue` comes only from `has_unwitnessed_patterns` (`conclude.rs` `state_with`), and `permits` requires `allow.residue`.
- A v3 reader refuses v4: `container.rs:133`, `version > max_version` gives `UnsupportedVersion`.
- A `Mismatch` shard cannot be folded away. The fold only ORs in witnesses; an observer whose `sel` differs produces a finding, not an `Accepted` entry; and a mismatch makes the run not verified.
- Tests: `wp189_unverifiable_shard_does_not_witness_pattern` and `result_v4_*` pass.

**Q5.** The numbers reproduce exactly: 10,251 sites, 9,730 joined, 218 `non_overloadable`, 303 `constraint_spine`, 0 not admitted. I sampled 10 joined, 5 `non_overloadable` and 5 `constraint_spine` admissions with seed 189 and checked each against the source; all 20 are correct. One joined sample, `ranges_base.h:117` `_S_noexcept<_Tp&>()`, is a real instance of K1.

**Q6.** The mutation table is below.

**Q7.** All green. The flaky `counterfactual_oracle_*` tests passed first time, all 5.

| Suite | Result |
|---|---|
| `slip_digest --lib` | 365 passed, 4 ignored |
| `slip_digest --test gpat` | 35 passed |
| `slip_verify --test relaxed` | 17 passed |
| `slip_model --test formats` | 48 passed |
| `slip_model --test editset` | 45 passed, `result_v4_*` included |
| `slip_cli --test verify_job` | 161 passed, the 4 `wp189_*` included |

## Mutation table
Each mutant was run against its named killing test, or against the whole `--lib gpat::tests` and `--test gpat` suites for my own. Each was reverted with `git checkout`.

| # | Result | Killing test |
|---|---|---|
| M1 (ADL and qualifier guard dropped) | survived (see N4) | — |
| M1b (M1 plus the `!fs.adl()` check dropped) | killed | `s6_2_closed_variable_other_byte_and_no_ns_rule_rejected` |
| M2–M20 | all killed | as named in the handback |
| O1–O4 | all killed | as named in the handback |
| A1a, A2, A3 | killed | `opt_a_constraint_spine_negative_pairs_strict` |
| A1b, my variant (fold on the spine collected) | survived (see N2) | — |
| X1, Option 2 admits an enum through a typedef | killed | `gpat::tests::opt2_predicate_…` |
| X2, the `Decltype` arm admits an enum | **survived (SF2)** | — |
| X3, `ParenExpr` one level down descended | survived (sound, see N3) | — |
| X4, witness fold keyed by `(pattern, 0)` | killed | `wp189_unwitnessed_site_produces_residue…` |
| X5, the global namespace gets `scoped` 2 | killed | 6 gpat tests |
| X6, `hider` without the before-site check | killed | `adversarial_hider_variants` |
| X7, `sel` from the first entry only | **survived (SF3)** | — |
| X8, `!` descended on the spine | **survived (SF1)** | — |

## Kiln findings
**K1, the ADL bit is wrong on an unqualified call with explicit template arguments that finds a class member.** By [basic.lookup.argdep]/3, ADL does not apply when ordinary lookup finds a class member. Kiln sets ADL bit 1 on the pattern `UnresolvedLookupExpr`. Without explicit template arguments it correctly sets bit 0.
```cpp
namespace n { struct X {}; template <class T> int g(X, int) { return 1; } }
struct B {
  template <class T> static int g(T, long) { return 2; }
  template <class T> int call(T t) { return g<T>(t, 0); }   // Kiln: ADL bit 1; clang: no ADL
};
int u() { return B{}.call(n::X{}); }   // clang prints 2 (B::g)
```
Kiln's row still selects `B::g`, which agrees with clang, so this is a flag-fidelity defect, not a wrong binding.

## State of the worktree
- `git status --short` is empty.
- The `relax.rs` debug patch is reverted.
- The probe was copied to `/Volumes/AgentWork/slip-helper/.build/review-189/zz_review189.rs` and deleted by explicit path.
- `/build/slip-helper/zz-189` is removed.
- The mutation scripts and every log are in `/Volumes/AgentWork/slip-helper/.build/review-189/`; the per-mutant results are in `mut_summary.txt` there.