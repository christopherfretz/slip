I found one wrong answer, three must-fixes and three should-fixes. The first review's wrong answer, B, C and D are closed, but A is still open. Writing `findings.md` was refused, so the full text is below. The worktree is clean: probes were copied to `.build/review-122/b/probes/` and the originals deleted by explicit path. No test hit status 137 or `capped-run … killed`. Every pair passes `clang++-19 -std=c++20 -fsyntax-only` on both sides; side A is `"\n"+src` and side B is `"#define B 1\n"+src`.

## Status of the first review's findings
| Item | Status | Probe result |
|---|---|---|
| Wrong answer (`loc_fk2`, with and without `int k;`) | **Closed** | With tables and the net on, `P<T*>` is refused (flags=1), with `unowned=0` and `tu_wide=0`. Without tables, the whole TU is refused. The variations are all refused with the net on: two declarations on one line (`loc_sameline1`), `loc_ns`, `loc_member_ps`, `loc_nested_ps` and `loc_macro`. |
| A (`SemaResolvedLookup`) | **Open on the orphan paths** | The non-orphan case `a1` is closed. With Rule 13 off, `a3`, `a4` and `a6` give `net_causes=[]` (M2). `a5` (`&f<T>`) is still refused, because its `UnaryOperator` stays Unaccounted. |
| B (`PatternCopySameLoc`) | **Closed** | `b1` is Unaccounted and refused. Each macro-argument occurrence gets its own raw Loc (`b4`, `b5`). In `b2` (two ULEs at one location), both are Unaccounted. |
| C (`NonDependentEvaluated`) | **Closed** | `c1` (`CXXUnresolvedConstructExpr`, deps=7) is Unaccounted and refused. There is a leftover in S3. |
| D (build) | **Closed** | The worktree builds. `--test reach` passes 10/10, including the record on/off byte check over all 7,996 sides. |

## Wrong-answer

**W1 (net off, which is production; also wrong with the net on). Kiln #2: a redeclared partial specialisation is matched against its forward declaration's head.**
- **Where:**
  - `kiln/crates/kiln_sema/src/templ/spec.rs:632-656`: `find_partial_decl` matches the existing partial specialisation. The definition's head goes only to `Sema::templ.partial_def_head`. Clang matches against the most recent declaration.
  - On Slip's side, `crates/slip_digest/src/reach.rs:541` refuses only the owning templated unit.
- **Pair:** `fk2_sem.cpp`:
  ```
  char f(int);
  template <class T> struct P { static constexpr int v = 0; };
  template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
  #ifdef B
  long f(long);
  #endif
  template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
  int use() { return P<long*>::v; }
  ```
  - clang-19 gives `v == 1` in A and `v == 0` in B. The reproduction below asserts both and compiles.
  - Kiln gives 1 on both sides.
- **Net off:** every unit is `equal`, including `use()`, `P<long*>`, `P<long*>::v::<value>` and `P<T*>`.
- **Net on, with tables:** only `P<T*>` is refused. `use()` and the `P<long*>` units stay determinate and `equal`.
- **Same behaviour elsewhere:** `fk2_args.cpp` (the `args_as_written` variant) behaves the same. In `loc_nested_ps`, `O<int>::P<T*>` stays determinate with the net on.
- **Caveat:** in B the two heads are token-identical but not equivalent, so B may be ill-formed NDR. clang-19 accepts both sides and gives different values.
- **Fix:**
  - Kiln: keep each redeclaration's head and `args_as_written` on `Ast`, and match against the most recent declaration.
  - Slip, until then, independent of the net: a partial specialisation with more than one written declaration whose head or arguments hold a dependent lookup marks indeterminate (`spelling/partial-redecl`) its own unit and every unit that instantiates from it.

## Must-fix

**M1. Over-refusal: with the net on and no `decl_extents`, the locator is empty and every owner is `None`.**
- **Where:**
  - `reach.rs:1184` returns an empty locator when extents are off.
  - `reach.rs:879-880` maps `None` to `NoOwner`, so `UnitAlreadyIndeterminate` (`reach.rs:1042`) can never fire.
  - `reach.rs:546-554` then refuses the whole TU.
  - Production parses get extents only with a transform (`crates/slip_cli/src/worker.rs:191-193`).
- **Measured** (`net_head.log` against `net_prefr1.log`):

  | Workload | Refused before FR1 | Refused after FR1 |
  |---|---|---|
  | libstdc++ small, `written=false` | 1/12886 | **12654/12886** (tu_wide=1, 239 unowned) |
  | libstdc++ broad, `written=false` | 1/25362 | **24819/25362** (451 unowned) |
  | libstdc++ small and broad, `written=true` | 1 each | 1 each |
  | pair suites, without tables | 0 | **1493 units on 112/7996 sides** (205 unowned) |
  | pair suites, with tables | 0 | 0 |

- **Why it went unseen:** the whole increase comes from `tu_wide_triggers`, which is 1 per TU here. The gate only parses with tables.
- **Fix:**
  - Either the worker sets `parse.written = true` whenever `reach_net` is on, or `apply_net` returns a single `reach/no-extents` cause when extents are off.
  - Add a test that parses without tables with the net on.

**M2. A is still open on the orphan paths: the audit fails open on the G1 hole family.**
- **Where:**
  - `reach.rs:795-797`: the orphan path accepts `is_resolved_kind || is_widened` without checking that the node is not an instantiation copy.
  - `reach.rs:682-695`: wrapper case 1. Its `r_id > e` ordering also holds for instantiation copies.
  - `reach.rs:799-800`: the "same owner" check is decided by location, and it is tautological. `r` sits at `e`'s loc, so the units always match. Only the parent-chain check at `:801` uses exact `ExprId`s. Mutant RB1 survives.
- **Pair `a3`** (Rule 13 off via `NO_REDECL_SPELLINGS`, tables on, net on):
  ```
  template <class T> void f(T);
  template <class T> auto g(T) -> decltype(f<T>)*;
  #ifdef B
  template <class T> requires (sizeof(T) == 8) long f(T);
  #endif
  int u = sizeof(g(1));
  template <class T> auto g(T) -> decltype(f<T>)* { return nullptr; }
  ```
  - The forward declaration's ULE at 3:42 (deps=7, orphan) is classed `read_elsewhere`. The reason is that `g<int>`'s reached instantiation DeclRefExpr sits at the same loc.
  - Result: `net_causes=[]`, unaccounted=0.
- **Similar shapes:** `a4` (member template, via `is_widened`) and `a6` (`decltype((f<T>))`, via wrapper case 1) behave the same.
- **Effect:** I found no wrong `equal` here, because the definition's own ULE changes the template unit. But the audit cannot see an unread forward-declaration spelling of this shape, which is what it exists to catch.
- **Fix:**
  - Accept a same-loc resolved node only when it is not an instantiation copy. Decide this by an exact identity, either Kiln #1's origin bits or an expression-to-owning-`DeclId` map.
  - Until then, class these nodes as Unaccounted and measure the gate's over-refusal.
  - Replace or remove the check at `:799-800`.

**M3. An Unaccounted node owned by a non-templated unit is dropped silently, including when the locator skipped its exact owner.**
- **Where:**
  - `reach.rs:541-545` ignores the node when `!u.templated_stream`, and no counter records it.
  - The skips at `reach.rs:1203` (`made_by_instantiation`) and `reach.rs:1207` (Derived) send the node to the enclosing namespace or class.
- **Pair:** `q2_explinst_ns.cpp` against `q2_explinst_tu.cpp`, shown under mutant RB3 so the node is Unaccounted:
  ```
  int f(int);
  #ifdef B
  long f(long);
  #endif
  namespace ns {
  template<int N> struct Bq { static void g(); };
  template<int N> void Bq<N>::g() { }
  template void Bq<sizeof(f(1L))>::g();
  }
  ```
  - At file scope, the same node has owner `None` and the whole TU is refused.
  - Inside `ns`, it is owned by the non-templated unit `ns`. The counters stay at 0 and nothing is refused.
- **Derived units:** RB6 shows these have written extents (a friend in a local class becomes `Bq<8>::g()`), and the skip re-routes their nodes.
- **Fix:**
  - Fail closed for an Unaccounted node in any unit: that unit, or the whole TU when the exact owner was skipped.
  - Measured cost is 0 extra refusals in the pairs and libstdc++.
  - The R10 test (`reach.rs:1832`) must change; it is what kills RB12, which implements this fix.

## Should-fix

**S1. The deleted `:371` filter is not redundant, so this round changes a digest with the net off.**
- **Where:** `crates/slip_digest/src/own_spelling.rs:369`. `Walk::redecls` (`crates/slip_digest/src/units.rs:1295`) keeps in-class declarations made by instantiation.
- **Counterexample:** `q4g_nested_class_tmpl.cpp`. For the explicit specialisation `template<> template<class U> auto O<char>::g(U u) -> decltype(f(u)) {…}` (10:44), `redecls` returns O<char>'s in-class member template (3:88), which is `made_by_instantiation`. In B its blob differs, so a `Fact::Redecl` is now emitted.
- **Byte comparison, net off, pre-FR1 against FR1:**
  - Compared over all 4,053 pair dirs × sides × tables on and off, both libstdc++ TUs and 37 probes.
  - The only change is `O<char>::g` on q4g side B.
  - With the filter restored (RB10), the output is byte-identical to pre-FR1.
- **Severity:** not a wrong answer, since it only adds sensitivity, but the claim in `spec/landed/digest/WP-122.md:98` is false.
- **Fix:** restore the filter, and add q4g as a pair.

**S2. Surviving mutants: RB1, RB2, RB7, RB8 and RB9 have no test.** Add unit tests:
- RB2: an orphan ULE beside a reached widened ULE with a smaller id must be Unaccounted.
- RB9: parent chains of equal length but different `ExprId`s.
- RB7: a node in an explicit instantiation's written arguments.
- RB8: a node in a body that lies outside the header extent.

**S3. The third disjunct of `SemaResolvedLookup` (`reach.rs:810-815`) fires when the owner is `None`.**
- `unit_templated` is false for `None`, which contradicts C's claim that owner `None` maps to Unaccounted.
- RB3 shows the disjunct carries 8 nodes, for example:
  - `differ/_/spelling-decl-explicit-instantiation`;
  - `spelling-decl-explicit-specialisation-member`;
  - `spelling-decl-opaque-enum-specialisation`;
  - `rev112b-b04-local-class-array-bound`.
- **Fix:** treat `None` as "templated unknown", and give an explicit instantiation's written extent to its own unit.

## Notes
- **Q2, early return:** the only early return in `apply_net` is `reach == None`, which happens only with the net off. The TU-wide marking runs after the loop (`reach.rs:532-555`).
- **Q2, Derived skip:** in `q2_derived_ns` and `q2_derived_tu`, the explicit member specialisation lands in the templated unit `O<char>::g` and is refused. No non-instantiated unit was hidden; the re-routing risk is M3.
- **Q3, record on and off:** `reach_gate_all_pairs` asserts `audit().output == digest()` over all sides, and it passes.
- **Q3, against main:** I did not dump `main` (7efa182f). It has no Rule 13, so every Rule-13 pair would differ by design. The baseline used is the pre-FR1 source with main merged.
- **Q6:** see M1. With tables, the net refuses 1 unit per libstdc++ TU (the Kiln #2 node) and 0 in the pairs, the same as before the fix round.
- **Kiln behaviours:**
  - Macro-argument occurrences get distinct raw Locs, which is correct and keeps B safe.
  - Instantiation copies share the pattern's raw Loc, which is why M2 cannot be closed without Kiln #1.

## Mutation table
Each mutant was run with `cargo test -p slip_digest --lib --test reach` and reverted with `git checkout`.

| ID | Mutation | Result |
|---|---|---|
| FM1a | `apply_net` skips an unowned node | KILLED (3 tests, including `locator_no_fallback_and_unowned_fails_closed_under_net`) |
| FM1b | fallback spans when extents are off | KILLED (`locator_no_fallback…`, `must_fix_c…`, `r13…`) |
| FM2 | orphan, owner and chain checks dropped | KILLED (`must_fix_a…`, `must_fix_b…`) |
| FM3 | `PatternCopySameLoc` drops `e > r` | KILLED (`must_fix_b…`) |
| FM4b | owner `None` treated as `NonTemplated` | KILLED (`must_fix_c…`) |
| RB1 | non-orphan owner check removed | **SURVIVED** (M2) |
| RB2 | orphan `is_widened` ordering removed | **SURVIVED** |
| RB3 | third disjunct removed | KILLED (gate, 8 nodes) |
| RB4 | wrapper case 1 disabled | KILLED (`reach_stdlib_units`) |
| RB5 | TU-wide refusal marks only templated units | KILLED |
| RB6 | Derived skip removed | KILLED (gate: `spelling-friend-in-local-class`) |
| RB7 | locator's `made_by_instantiation` skip removed | **SURVIVED** |
| RB8 | body-span rows dropped | **SURVIVED** |
| RB9 | parent chain compared by length only | **SURVIVED** |
| RB10 | `:371` filter restored | **SURVIVED** (changes only q4g B; S1) |
| RB11 | widest interval instead of tightest | KILLED (gate, stdlib) |
| RB12 | net also refuses non-templated owners (fix for M3) | KILLED by `r10_net_checks_templated_stream_predicate`, a design test that M3 says to change |

## Kiln reproduction for question 5
```
// shape of libstdc++ 14 bits/stl_iterator_base_types.h:196:14 (forward decl: bits/iterator_concepts.h:74-75)
char f(int);
template <class T> struct P { static constexpr int v = 0; };
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
#ifdef B
static_assert(P<long*>::v == 0);   // clang-19: ok. Kiln: fails (computes 1)
#else
static_assert(P<long*>::v == 1);
#endif
```
- With `-DB`, clang checks the most recent declaration's requires-clause, which sees `f(long)`, so the partial specialisation does not match.
- Kiln uses the forward declaration's head (`spec.rs:632-656`).
- The ask for Kiln: keep each redeclaration's head and `args_as_written`, and match against the most recent declaration.
- **Answer to question 5:** with the net off this is a wrong `equal` in production (W1, pair `fk2_sem.cpp`).
- The libstdc++ node itself is benign, because both declarations spell `is_object_v<_Tp>` identically.

Files are in /Volumes/AgentWork/slip-helper/.build/review-122/b/:
- kiln2_repro.cpp
- probes/ (zz_inline/, zz_lib/)
- mut/ (summary.txt and one log per mutant)
- dump_head.txt, dump_prefr1.txt, dump_rb10.txt
- net_head.log, net_prefr1.log, explinst_rb3.log, q4.log