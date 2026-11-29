I couldn't write `/Volumes/AgentWork/slip-helper/.build/review-122/c/findings.md` (the harness refused report files), so the full findings are below. The worktree is clean at the end: `git status --short` is empty, all temporary edits are reverted and the `zz_` files deleted. `/build/slip-helper/zz-rev122c-testroot`, `/build/slip-helper/rev-122c-main` and `/build/slip-helper/target-rev-122c-main` are removed.

# WP-122 FR2 re-check (neon PR #24, head b57a0f58, main 7bf430e5 merged)

**Where things are:**
- Probes: `/Volumes/AgentWork/slip-helper/.build/review-122/c/probes/`, 47 files. All pass `clang++-19 -std=c++20 -fsyntax-only` on both sides (side A = `"\n"+src`, side B = `"#define B 1\n"+src`).
- Probe harness: `/Volumes/AgentWork/slip-helper/.build/review-122/c/zz_probe.rs` (Rule 13 on/off, net on/off, tables on).
- Byte-dump tests: `/Volumes/AgentWork/slip-helper/.build/review-122/c/zz_dump_head_dbg.rs` and `/Volumes/AgentWork/slip-helper/.build/review-122/c/zz_dump_main.rs`.
- Mutants: `/Volumes/AgentWork/slip-helper/.build/review-122/c/mut/` (`mutants.py`, `run.sh`, `run2.sh`, `results.txt`, `results2.txt`, logs).

## Wrong-answer (production)
None found.
- Production runs with the net off: `crates/slip_cli/src/verify_job.rs:371,407,558,759`, `locate.rs:145`, and `worker.rs:187`, which passes `false`.
- With the net off, head's digests match main's byte for byte except where Rule 13 is meant to change them (see S1 below).
- W1 (Kiln #2) is still a production wrong `equal`. It is a known Kiln defect, held as pending pairs by the coordinator's ruling.

## Must-fix

**MF1. Head's `slip_digest` lib tests do not compile.**
- The merge b57a0f58 brought in main's two new `Options` literals without the new field.
- `crates/slip_digest/src/records.rs:976-981` and `:1060-1065` (test module) lack `reach_net: false`, giving E0063 `missing field reach_net`.
- `cargo test -p slip_digest --lib` therefore fails at head, so the claimed `reach::tests` results were never run on this head, and the coordinator's full gate will fail.
- **Fix:** add `reach_net: false,` after `rule_use: false,` in both literals. With that local patch every lib test below passes.

**MF2. M2 is not closed as a class.** The third `SemaResolvedLookup` disjunct accepts an unowned replacement for an owned pattern lookup in a templated unit.
- **Where:** `crates/slip_digest/src/reach.rs:1636-1646`, the term `ctx.expr_owners.is_unowned(r_id) || …`. It is not gated by `UnitStatus`; FR1 had `!unit_templated`.
- **Root cause:** `ExprOwnerMap` (`reach.rs:776-1500`, `walk_type` at `:1058`) does not map converted non-type template-argument expressions held in a type, for example the `DeclRefExpr` for `f` in `X<f>::v`. That replacement counts as "unowned", so any unreached owned orphan lookup at the same `Loc` is classed `read_elsewhere/sema_resolved_lookup`.
- **Probe** `probes/e12g_req_moved.cpp`. clang accepts both sides, and its `static_assert`s prove the meaning changes: `sizeof(h(1))` is 4 in A and 1 in B.
  ```
  template <class U> void f(U);
  #ifdef B
  void f(int);
  #endif
  template <void (*p)(int)> struct X { static constexpr bool v = (p == &f<int>); };
  template <class T> requires (X<f>::v) int h(T);
  #ifndef B
  void f(int);
  #endif
  template <class T> char h(T);
  int u = sizeof(h(1));
  template <class T> requires (X<f>::v) int h(T) { return 0; }
  ```
- **What happens** with Rule 13 off (the "unread spelling" vehicle) and the net on:
  - Side B's forward-declaration node at `main.cpp:7:32` is classed `read_elsewhere/sema_resolved_lookup`, with `net_refusals=0`.
  - The unit `template <class> requires (X<f>::v) int h(...)` comes out `equal`. Only its `<operands>` part changes, so the overall verdict holds today by luck.
- **Same pattern** in `e12a_treq.cpp` and `e12b_req.cpp`. The owned lookup at `main.cpp:8:59` (owner d33) is accepted because replacements x7/x8 are unowned and unreached.
- **Fix, tested as mutant P1:** accept an unowned replacement only when the lookup is unowned too:
  ```rust
  && ((ctx.expr_owners.is_unowned(r_id) && ctx.expr_owners.is_unowned(e))
      || (unit_state == UnitStatus::NonTemplated && ctx.same_exact_owner(r_id, owner)))
  ```
- **P1 results:**
  - It passes every `reach::tests` test and the `--test reach` gate (4,204 dirs, 8,292 sides). The blessed table is unchanged and nothing is over-refused.
  - It refuses e12a, e12b and e12g (`INDET[Unaccounted("spelling/unreached")]`).
  - Restoring FR1's gate instead (`unit_state == NonTemplated`, mutant P2) over-refuses 2 nodes in `differ/_/operands-bit-int` (`bt`).
- **Durable fix:** make `ExprOwnerMap` walk the converted template arguments of types. Today 71 orphan nodes are left unowned (mutant O1 lists them: declarator qualifiers, explicit instantiations, `_BitInt(N)`, placeholder constraints). Add e12g as a unit test with Rule 13 off.

**MF3. M3 is not closed when an exact owner's extent spans two files.** The locator row is dropped and the node goes to the enclosing unit.
- **Where:** `reach.rs:2216-2232`, `record_locator_span`. When `lo` and `hi` expand to different files (the `&& f1 == f2` check at `:2230`), no row is recorded at all, neither `Unit` nor `Skipped`, so `unit_at` falls through to `ns`.
- **Probe** `probes/m5b_split_moved.cpp`. clang accepts both sides.
  ```
  int f(int);
  #ifdef B
  char f(long);
  #endif
  namespace ns {
  #include "head.inc"          // head.inc: template <class T>
  requires (sizeof(f(T())) == 1) struct S;
  }
  #ifndef B
  char f(long);
  #endif
  namespace ns {
  template <class T> requires (sizeof(f(T())) == 1) struct S {};
  }
  ```
- **What happens** with Rule 13 off and the net on:
  - The nodes at `main.cpp:8:18` and `8:20` are Unaccounted with `unit="ns"`.
  - `ns` is refused and `ns::S` comes out `equal`, a wrong `equal` under the net. With Rule 13 on, `ns::S` is CHANGED.
  - `m5_split_head_inc.cpp` routes the same way: `ns` is refused, and `g` is CHANGED only because its definition is read.
- **Fix:** when `f1 != f2`, follow the include chain and record a piece per file, or record a `Skipped` row at the include site in the outer file (a TU-wide refusal). Never record nothing.
- **Test gap:** mutant O7, which drops `f1 == f2`, survives.

## Should-fix (over-refusal, tests, docs)

**SF1. The W1 pending pairs reproduce the defect, but their expect files are incomplete and will fail once Kiln is fixed.** With `# pending` removed:
- `differ/_/spelling-redecl-partial-spec-requires` reports `expected but not seen: [Changed("use()")]` and `seen but not expected: [Added("f(long)")]`.
- `spelling-redecl-partial-spec-args` reports `expected but not seen: [Changed("P<type-parameter-0-0 *, sizeof(f(T()))>")]` and `seen but not expected: [Added("f(long)")]`.
- Both reproduce Kiln #2 (the expected change is not seen), but each lacks `added f(long)`; compare `spelling-redecl-nested-class-tmpl/expect.txt`.
- **Fix:** add `added f(long)` to both `expect.txt` files.

**SF2. The docs understate W1.**
- `spec/digest-kinds.md:1620-1627` (the Rule 13 "Limitation") presents it as a coverage gap.
- With the net off, `fk2_sem` is a production wrong `equal`: Kiln computes `P<long*>::v == 1`, where clang gives 0.
- `spec/landed/digest/WP-122.md:65` is accurate.
- **Fix:** say in `digest-kinds.md` that `use()` stays wrongly `equal` until Kiln #2 lands.
- No production path relies on it: pending pairs are skipped, and `reach_stdlib_units` only blesses the libstdc++ Kiln #2 node as a tripwire.

**SF3. `decl_within_owner` accepts the owner's own instantiation copies, and no test checks it.**
- `reach.rs:1528`. Mutant O5 (`return true;` in place of `owner_is_expl_inst || !made_by_instantiation(w, d)`) survives all lib tests, the gate, and all 47 probes with no verdict change.
- I could not build a counterexample.
- **Fix:** add a unit test where the reached replacement is in `f<int>` and its `template_info.pattern` is the owner itself.

**SF4. `slip_digest` with the net on and no `decl_extents` still refuses the whole TU.**
- `reach.rs:2027-2031` returns an empty locator, and `apply_net` then refuses every unit.
- M1's fix lives only in `slip_cli` (`worker.rs:175-180`). Any other caller that turns the net on (`slip_script`, a future verify job) will over-refuse silently.
- **Fix:** assert in `Options::reach_net` that `decl_extents` is required, or document it there, or return a distinct cause such as `reach/no-extents`.

## Notes
- **N1.** `differ/_/spelling-redecl-nested-class-tmpl` does not kill the S1 mutant.
  - With the filter removed the pair still passes, because `O<char>::g` changes on both sides either way.
  - Only `reach::tests::s1_q4g_redecl_skips_instantiated_member_template` kills it.
  - `spec/digest-kinds.md:1615` ("pinned by `differ/_/spelling-redecl-nested-class-tmpl`") and `docs/wp/WP-122.md:209` overstate the pair; they should cite the unit test.
- **N2.** M1 is closed only because the fix changes nothing.
  - `worker.rs:214` already sets `parse.written = true` unconditionally, as main does, and `map_shard` passes `reach_net=false` (`:187`). So `ensure_reach_net_written` has no effect in production and costs no memory.
  - No RSS figure for `written` or for `ExprOwnerMap` appears in `spec/landed/digest/WP-122.md:149-165`. `ExprOwnerMap` is built per audit and should be measured before the net is turned on.
- **N3.** The tests at `worker.rs:620` and `:684` write under `std::env::temp_dir()` (`/tmp`), against the host rule. They should use `SLIP_TEST_ROOT`.
- **N4.** The `LocateHit::Skipped` sentinel never fires on natural input.
  - Every non-friend `Derived` skip on libstdc++ has 0 extent rows (`ext/numeric_traits.h` variables, fields with no `loc`), and the 16 friend skips take the `continue` path.
  - The tests simulate it by flipping a class, so its coverage is synthetic.

## Answers by question

1. **M2 as a class.**
   - **a1–a6, Rule 13 off, net on:** a1, a3, a4, a5 and a6 are refused; a2 comes out CHANGED, so it is detected.
   - **a1–a6, Rule 13 on:** all are CHANGED.
   - **`ExprOwnerMap` constructs that map to the digesting owner:**
     - default argument (e1, e1b)
     - default member initialiser (e2)
     - template default argument (e3, e11)
     - `requires` (e4) and `noexcept` (e5)
     - lambda in a default argument (e6)
     - structured binding (e7)
     - `#include`d body (e8, e8b)
     - macro with two bodies (e9, e9b)
     - node shared by instantiations (e10)
   - **Unowned and unmapped nodes:** no reached node is unowned. An unmapped node is refused, never dropped: mutant O8, which drops default-argument mapping, fails closed with 12 Unaccounted nodes and 10 refusals.
   - **Still open:** MF2.

2. **M3.**
   - A non-templated owner is refused correctly (m2).
   - Friend `Derived` (m1, m3) gives an indeterminate owner via `spelling/friend-name`.
   - These are refused in the right unit:
     - head split across a macro and an include (m4)
     - body split across a macro and an include (m6)
     - forward-declaration tail as a macro argument (m7)
   - A skipped owner nested in another skipped owner cannot be produced naturally (N4).
   - **Still open:** the cross-file extent (MF3).

3. **M1 and production.**
   - The net is off in production.
   - `written` was already forced in the worker on main, so no digest byte changes. The `--test reach` on/off byte check passed, and record bytes were equal on/off on every probe side.
   - Memory is not measured (N2).

4. **S1: closed.**
   - **Net off, Rule 13 off:** head equals main byte for byte over all 8,272 pair sides on main, both libstdc++ TUs, and 40 probes × 4 modes. For the TUs only the resource-directory path bytes differ, which comes from the checkout path.
   - **Net off, Rule 13 on:** no existing pair changes. Only the new pairs and 16 probes with redeclarations differ, as intended.
   - On q4g only the pattern `O::g` differs, and `O<char>::g` is byte-identical to main.
   - The pair does not fail on the S1 mutant, but the unit test does (N1).

5. **Sweep bugs.** Routing is correct in all five probes:
   - k1: two functions plus a third from a nested macro
   - k2: the same macro twice on one line
   - k3: a body as a macro argument
   - k4: two arguments split
   - k5: an identity macro

   Mutants F-macro, F-skipbody and O6 (innermost expansion only) are all killed.

6. **W1.** The pending pairs reproduce the defect, but their expect lines are incomplete (SF1) and the docs understate it (SF2). Nothing in production relies on it.

7. **Mutants.** See the table below.

8. **Regressions.** All pass with the MF1 patch applied locally (reverted afterwards). There was no status 137 and no capped-run kill.

   | Command | Result |
   |---|---|
   | `slip_digest --test reach` | 10 pass |
   | `slip_digest --test written_on_off` | 8 pass |
   | `slip_digest --test differ` | pass |
   | `slip_digest --test equal` | pass |
   | `slip_digest --lib reach::tests` | 38 pass |
   | `slip_cli --lib worker` | 8 pass |
   | `slip_cli --test pitfalls` | 21 pass |

## Status of second-review items
| Item | Status |
|---|---|
| W1 | OPEN, waiting on Kiln #2. The pairs reproduce it; expect lines incomplete (SF1, SF2) |
| M1 | CLOSED, only because the fix changes nothing in production; SF4 for library callers |
| M2 | a3/a4/a6 orphan paths CLOSED; the class is OPEN (MF2) |
| M3 | CLOSED for single-file, macro and body cases; OPEN for split-file extents (MF3) |
| S1 | CLOSED: byte-identical to main with the net off; the pair does not pin it (N1) |
| S2 | CLOSED: RB1, RB2, RB7, RB8, RB9 all killed |
| S3 | CLOSED: S3a and S3b killed |

## Mutation table
Each mutant was applied alone, run with `cargo test -p slip_digest --lib -- reach::` and `--test reach`, then reverted with `git checkout`. RB1–RB9 are the second review's survivors; F-* are FR2's; S1 is the S1 mutant; O1–O8 are mine; P1/P2 are fix candidates.

| Mutant | Change | Result |
|---|---|---|
| RB1 | non-orphan path drops `same_exact_owner` | KILLED by `s2_rb1_and_rb9…` |
| RB2 | `is_widened` drops `r > e` | KILLED by `s2_rb2…` and the gate |
| RB7 | locator keeps implicit instantiations | KILLED by `s2_rb7…` and the gate |
| RB8 | body-span rows off | KILLED by `s2_rb8…` |
| RB9 | parent chain compared by length only | KILLED by `s2_rb1_and_rb9…` |
| F-M2 | orphan path drops `same_exact_owner` | KILLED by 3 lib tests and the gate |
| F-M3 | net skips non-templated units | KILLED by `r10…` and `adv_m3…` |
| F-S3a | third disjunct drops `!= NoOwner` | KILLED by `s3…` |
| F-S3b | no explicit-instantiation extent | KILLED by `s3…`, `adv_s3…` and the gate |
| F-macro | `by_macro` off | KILLED by `adv_m2_m3_macro…` and `adv_m2_macro_two_decls…` |
| F-skipbody | Skipped body span off | KILLED by `adv_m3_skipped_derived_cross_file_body_span` |
| S1 | `redecl_spellings` drops `!made_by_instantiation` | KILLED by `s1_q4g…` only; the `differ` pair passes (N1) |
| O1 | third disjunct drops the unowned acceptance | KILLED by the gate (71 nodes over-refused) and `adv_s3…` |
| O2 | `same_exact_owner` accepted in templated units | KILLED by the blessed table only (4 nodes move) |
| O3 | no Skipped rows | KILLED by 2 `adv_m3…` tests |
| O4 | friends treated as Skipped | KILLED by the gate (12 unowned, 8 TU-wide) |
| O5 | `decl_within_owner` accepts the owner's instantiations | **SURVIVED** (SF3) |
| O6 | macro locator uses the innermost expansion only | KILLED by `adv_m2_m3_macro…` and `adv_s3…` |
| O7 | `record_locator_span` drops `f1 == f2` | **SURVIVED** (MF3) |
| O8 | `ExprOwnerMap` drops parameter default arguments | KILLED by the gate (fails closed) |
| P1 | fix candidate for MF2 (both unowned) | passes everything; refuses e12a, e12b, e12g |
| P2 | fix candidate: FR1's NonTemplated gate | gate fails: 2 nodes over-refused |

## Kiln findings
Kiln #2 is unchanged. Self-contained reproduction: clang-19 accepts both sides, but Kiln with `-DB` computes `P<long*>::v == 1`, so the `static_assert` fails.
```
char f(int);
template <class T> struct P { static constexpr int v = 0; };
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
#ifdef B
static_assert(P<long*>::v == 0);
#else
static_assert(P<long*>::v == 1);
#endif
```
- Kiln matches against the forward declaration's head and drops the definition's `TemplateParamList` and `args_as_written` (`kiln_sema/src/templ/spec.rs:632-656`).
- The ask for Kiln: keep each redeclaration's head and match against the most recent one.

No new Kiln defects. MF2 (unowned converted template arguments) is a gap in Slip's `ExprOwnerMap`, not in Kiln.