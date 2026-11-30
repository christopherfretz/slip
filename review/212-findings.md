**Verdict: FIX.** There is no wrong answer. Keys are correct and production reports W1 as a difference. The fix round is small and touches printed names and docs only.

## Findings

**MF1: same referent, different pointer type, one printed name.** This predates WP-212 and was already broken on main's `names.rs`, but it is in Q2's class. It also contradicts the new §6.1 sentence saying that everything a key holds is printed.
- Reproduction (`zz_review212::q1_pointer_type_differs_same_referent_names`):
  ```cpp
  void f(int) noexcept {} int x;
  template <auto p> int ei() { return 0; }
  template int ei<&f>();  template int ei<static_cast<void(*)(int)>(&f)>();
  template int ei<&x>();  template int ei<static_cast<const int*>(&x)>();  template int ei<static_cast<const void*>(&x)>();
  ```
- Slip: 5 distinct keys (correct), but only 2 names. `ei<&f(int) noexcept>()` covers 2 keys and `ei<&x>()` covers 3.
- clang: 5 symbols. `_Z2eiITnDaXadL_Z1fiEEEiv` and `…XcvPFviEadL_Z1fiEE…` differ, as do `…adL_Z1xE…`, `…cvPKiadL_Z1xE…` and `…cvPKvadL_Z1xE…`.
- Fix: in `TypedNull::write_const`, print `(T)` when the pointer value's type differs from the referent's own pointer type, the same way the typed-null case already works.

**MF2: a one-past-the-end subobject pointer prints as the next member.** Also predates WP-212; the printing comes from Kiln's `consts.print`.
- Reproduction (`zz_review212::q1_subobject_offsets_and_union_members`): `struct P{int a; int b;} s;` with `template int ei<&s.a + 1>();` and `template int ei<&s.b>();`.
- Slip: two keys, both printed `ei<&s.b>()`.
- clang mangles the two differently: `…soiL_Z1sE4pE…` (with the past-the-end flag) against `…soiL_Z1sE4E…`.
- Fix: print `past` in names.rs, or send it to Kiln's printer batch.
- The other 7 subobject shapes have distinct names: base vs member, union `.a`/`.b` (keys and names both distinct), `&d.i` vs `&d.m.i`, and union-member TPOs (`ev<V{{.a = 1}}>` vs `ev<V{{.b = 1}}>`).

**SF1: `display_name` changed on real code, and that isn't documented.** The handback says only one fixture changed. Comparing `display_name` over every declaration of three LLVM TUs, before and after:

| TU | changed / distinct names | time before → after |
|---|---|---|
| StringRef.cpp | 4,472 / 30,794 | 28 → 67 ms |
| APInt.cpp | 3,486 / 29,173 | 25 → 53 ms |
| Instructions.cpp | 16,851 / 115,251 | 158 → 370 ms |

- What changed: scope specialisations now print defaulted arguments (`__alloc_traits<std::allocator<char16_t>, char16_t>::…`, `__promote<double, false>::__type`), and members of a function scope print canonical types and template arguments (`__stoa<double, double, char>(…)::_Range_chk::…`). Each TU also has 10 more distinct names than before.
- This brings `display_name` in line with the walk's names, which already printed `Pr<double, false>`. That looks like an improvement, but it changes what `slip_refactor` relocate's existing list and the migrate `stay`/`moves` name index (fold.rs `normalise_signature`) match on. Their comment "display_name … is unchanged" (`slip_reduce/src/fold.rs` around line 1638) is now stale.
- Needs: a line in the handback/spec, a fix to that comment, and the coordinator's acknowledgement.

**SF2: "For Kiln #3" is incomplete.** It names only explicit instantiations. The same gap affects calls with explicit template arguments (`ei<f>()`, `ei<&t>()`), which are far more common, and a single function template with no overloads. The standalone reproduction is below. I checked `slip rename` on all four forms: each is loud (`not_parsed`, nothing written), never silent.

**SF3: two different local statics get one display name.** `S<&s>` is printed for both `f1()::s` and `f2()::s`. The walk gives them one key, flagged indeterminate (`key/local-ref`), so `slip verify` refuses loudly (`indeterminate_only`, 8 findings). It is not a wrong answer, but the display collision remains (`q2_local_static_referents_unique`).

**SF4: the documented printed forms don't match the output.** `docs/wp/WP-212.md` and `spec/landed/digest/WP-212.md` say W1 prints `ei<&f<int>(int)>()`. `spec/verify.md` §6.1 uses that form and also `ei<&(void f<int>(int))>()`. The code prints `ei<&(void f<int>(int))>()`.

**Out of scope, for the coordinator:** `slip rename --from legacy::f --to g` on `S<legacy::f> s;`, where `f` is a template, gives a false `mismatch` (`derived_changed s::<operands>`). It is loud.

## Answers
1. **Keys: confirmed right.** Every probe gives distinct keys where clang gives distinct specialisations, and the same key on spelling-only changes. W1 matches neon's keys (`751eeb93…` / `bae41b10…`).
   - Probed: overloaded `operator()`; anonymous vs named namespace; `extern "C"` declared in two namespaces vs `extern "C++"`; lambda `+l1`/`+l2` (`l1::local(0)::__invoke(int)`); static member vs free function; 8 subobject shapes; a TPO equal by value with a different type (`&X{1}` vs `&Y{1}`); variable template, alias template and concept-id (`g` changed); a dependent `ei<&T::f>` in an instantiated primary (`X<P>::g` changed); a call `ei<f>()`.
   - String literals and `__func__`: clang refuses them ("pointer to subobject of string literal is not allowed").
   - Local statics: one key but indeterminate, so a loud refusal (SF3).
2. **Names:** MF1, MF2, SF3. `noexcept` printing is consistent: `noexcept(true)` and `noexcept(sizeof(int)==4)` print the same as `noexcept`. clang's `nm -C` does not show `noexcept` on referents, but that is harmless. Local classes, lambdas, and chains up to 48 deep with only the innermost overload different are all unique. All `slip_cli` tests pass, but other outputs did change (SF1).
3. **Production:** with the CLI's defaults (reach net off), `slip verify` on W1 reports a mismatch: `removed ei<&(void f<int>(int))>()`, `added ei<&f(int)>()`, `added f(int)`. With the reach net on, both sides are `indeterminate`, a loud refusal.
4. **Migration:** with `relocate legacy => :: acme`, the three shapes plus the overloaded call verify as `verified`.
   - Two-view hazard: dependency headers declare both `legacy::dep` and `acme::dep`. Respelling a dependency referent to `acme::dep` is caught (`removed ei<&legacy::dep(int)>()` / `added ei<&acme::dep(int)>()`); keeping `::legacy::dep` verifies.
   - The `rename` miss is the same Kiln gap (`written_refs` shows `f -> (unresolved)`). It is never silent.
5. **Mutants:** table below. 13 are killed by non-`zz` tests; M13 survives and looks equivalent.
6. **Cost:**
   - `digest` with names on: within noise, and walk-name bytes identical before and after (e.g. 3,125,584 B on StringRef).
   - `display_name`: about 2.2–2.7× slower, with 4–13% more bytes.
   - Quadratic: `write_plain_chain` and `write_qualified_decl` print each ancestor's full Kiln qualified name and then strip the prefix, which is O(depth²) per name. On the deep-chain probe this is mild (48 levels in 54 ms, 616 characters).
   - All timings are debug builds.

## Mutant table
M0 is the unmutated baseline: no non-`zz` test fails, and four `zz` probes fail as expected.

| ID | Mutation | Non-`zz` killer |
|---|---|---|
| M1 | no `spec_args` on referent | differ (`wp212-w1-cls` and 9 others), `nttp_referent::in_tu_…` |
| M2 | no `function_suffix` | differ, every `nttp_referent` test, `names::tests::specialisation_arguments_are_qualified` |
| M3 | no return type | differ (`wp212-w1-cls`…), `nttp_referent::in_tu_…` |
| M4 | no `noexcept` | differ `wp212-noexcept-auto` only |
| M5 | no TPO value | differ `wp212-ptr-to-tpo`, `in_tu_…` |
| M6 | no diamond path | differ `wp212-member-ptr-diamond`, `in_tu_…` |
| M7 | no aggregate relocation paths | differ `wp212-class-nttp-diamond`, `in_tu_…` |
| M8 | `scoped_names` in `entity_name` | `nttp_referent::in_tu_…` |
| M9 | Kiln enumerator names | `nttp_referent::inline_namespace_…` |
| M10 | key `PtrBase::Function` by name (first version didn't compile; fixed and re-run) | differ, `nttp_referent::explicit_instantiation_…`, `in_tu_…`, `explicit_object_…` |
| M11 (Q1) | pointer offset not keyed | differ `Scalar/Pointer.offset`, `_/value-pointer-to-subobject` |
| M12 (Q1) | union path not keyed | differ `Scalar/Pointer.unions` |
| M13 (Q2) | drop `ast.first` in `decl_name` | **survives**, including my redeclaration probe. Kiln's value appears to hold the canonical declaration, so it looks equivalent. |
| M14 (Q2) | no scope arguments in `write_plain_chain` | `names::tests::specialisation_arguments_are_qualified`, `nttp_referent::in_tu_…`, `explicit_object_…` |

Both source files' SHA-256 matched the original after every run.

## Kiln reproduction (standalone, for kiln-helper)
`kiln -std=c++20 -fsyntax-only -fkiln-dump-written-refs k3.cpp` (clang accepts the file):
```cpp
template <class U> void f(U) {}
void f(int) {}
template <class U> void t(U) {}
struct C { template <class U> void m(U) {} void m(int) {} };
template <void (*p)(int)> int ei() { return 0; }
template <void (C::*p)(int)> int em() { return 0; }
template <void (*p)(int)> struct S {};
template int ei<f>();      // 8:17  expr 'f' -> (unresolved)
template int ei<t>();      // 9:17  expr 't' -> (unresolved)
template int em<&C::m>();  // 10:21 expr 'm' -> (unresolved)
int a = ei<f>();           // 11:12 expr 'f' -> (unresolved)
int b = ei<&t>();          // 12:13 expr 't' -> (unresolved)
S<f> s;                    // 13:3  expr 'f' -> f@2:6   (control: resolved)
```
Expected: each entry names the declaration that overload resolution picked for the template argument: `f(int)`, `t<int>`, `C::m(int)`, `f(int)`, `t<int>`. The orphan `UnresolvedLookupExpr` at 8:17 also has no replacement node (reach audit: `unaccounted`).

## Files
- Probes: commit `d6cbcac29` in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-212`, not pushed. Files: `crates/slip_digest/tests/zz_review212.rs` (34 tests; 3 fail by design: MF1, MF2, SF3) and `crates/slip_digest/tests/zz_review212_perf.rs`.
- Scratch in `/Volumes/AgentWork/slip-helper/.build/review-212/`:
  - `mut/` (mutant runs; `summary1.txt` has the first batch, `summary.txt` the M10/M13 re-run)
  - `dump/` (`display_name` before/after)
  - `q3/`, `q4/`, `q4r/`, `q1ls/`, `kiln3/` (CLI and Kiln probes)
- `/build/slip-helper/zz-review212` has been removed.