# WP-122 FR3 re-check (reach audit, Rule 13, reach net; trusted base)

The harness refused to write `findings.md`, as it did for the previous reviewer, so the findings are below. I re-checked head 65bad21e, which holds main 43cec8fc. The worktree `slip/.worktrees/rev-122c` ends clean. My temporary worktree `zz-186d`, its target directory and `/build/slip-helper/zz-122d` are removed. Nothing was written in gate-186. Probes, logs, mutants and the harnesses (`zz_probe.rs`, `zz_std.rs`, `mut/mine.py`) are in `/Volumes/AgentWork/slip-helper/.build/review-122/d/`.

## Verdict

**Merge FR3 as trusted base. Nothing in FR3 must change.**

- I found no wrong answer that FR3 introduces or leaves open in its scope. Every probe gave `WRONG=none`, judged with the net on and off and with Rule 13 on and off. That covers about 90 pairs, including re-check c's 47.
- All of Q6's regression suites pass.
- **The merged tree is still red.** 65bad21e merged with main 96c95f0b fails `reach_gate_all_pairs` (item G below). That is a WP-126 and Kiln gap which the net reports correctly. It needs the interim fix in G before the merge gate can pass.
- I found one older digest wrong answer (W1). The net catches it, but production runs with the net off.

## Wrong answers

**W1. The digest misses an explicit instantiation whose function-pointer template argument changes referent: `ei<&f>()` stays `equal` with the net off.** This predates FR3 and is not in reach code.

```cpp
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
```

- **Clang proof** (`cc/ex1/proof.cpp`): with `is_tmpl_spec<p> = (p == &f<int>)`, side A satisfies `static_assert(is_tmpl_spec<f>)` and side B satisfies `!is_tmpl_spec<f>`. `nm -C` shows A emits `ei<&(void f<int>(int))>` and B emits `ei<&(f(int))>`.
- **Kiln is right.** `probes/ex/ex2` has 0 errors on both sides with those static_asserts, and `is_tmpl_spec<&f>::<value>` is CHANGED.
- **Slip, net off:** the only change reported is `added f(int)`. Both specialisations get the key and name `ei<&f>()`.
- **Fix (digest, not reach):** key and print the referent of a function or variable template argument with its full signature or template arguments. Add the pair as a `differ` test.
- With the net on it is refused (`main.cpp:7:17` ULE, unaccounted). I withdraw my earlier draft note that called this refusal an over-refusal.

## G. The gate-186 failure (`equal/_/wp126-sweep-constraint-requires-expr` side A, `17:49` and `18:39`)

**WP-126 does not read those nodes because Kiln keeps no row for them. It is not a reach classification gap.**

- **Side A** declares an *unqualified* friend class template, `... friend struct In;`, which names the member template `O::In`.
- **Kiln** records a `FriendForm` Class row with heads only for a qualified friend (gate-186 `kiln/crates/kiln_sema/src/class/friend.rs:1027-1041`).
- **WP-126**, on `FriendFormAnswer::None`, writes only the target's head (`own_spelling.rs:1173-1181`). The friend's own head, with its `a + b` and `a == b`, is never walked. The doc comment at `:1160-1165` already names this as pending a Kiln fix.
- **The reach audit is right:** the nodes are orphans placed by exact extent in `O::S::<friend O::In>`, and the net refuses that unit.
- **Side B** (`friend struct O::In`, qualified) has the row, and its heads are read.

I confirmed it on a temporary worktree of aad9b9d2 (probes `g186`, `g186b`, `g186c`):

| Probe | clang | Net off (Rule 13 on and off) | Net on |
|---|---|---|---|
| fr1: B adds member `O::f(int)`, instantiated | B rejected ("requires clause differs") | `O`, `O::S::<operands>` change | refused |
| fr2: same, not instantiated | both accepted | same | refused |
| fr3: friend head differs from the target's, not instantiated | accepted (IFNDR) | **only `added f(int)`; friend unit equal** | refused |
| fr4: equivalent heads, B adds `::f(int)` (valid) | accepted | `O::In`, friend unit and instances CHANGED | refused (over-refusal) |
| fr5, fr7: friend introduces a new namespace-scope `In` | accepted | CHANGED | 0 refusals |
| fr6: non-template enclosing class, valid | accepted | CHANGED | refused (over-refusal) |

- **Valid programs:** no wrong answer. The friend's head must be equivalent to the target's, which is read.
- **IFNDR input:** a missed change with the net off (fr3).
- **With the net on:** an over-refusal on valid input, which is what fails this gate pair.

**Fix.**
- **Durable (Kiln, K1):** record a Class row with heads for the unqualified form and check it against the target. Then WP-126 reads the friend's own heads through `write_friend_heads_key`.
- **Interim (Slip):** bless exactly these 2 nodes as a Kiln tripwire in `reach_gate_all_pairs`, the way the libstdc++ Kiln #2 node is blessed. The test should fail if they vanish or if any other node appears.
- **Do not** add a reach classification rule for them, and do not refuse every unqualified friend class template: `template<class> friend class X;` is common in libstdc++.

## Must-fix

None.

## Should-fix

- **SF1. FR3's claim that `MF3-no-inner-pieces` is "not observable" is wrong.** The code is correct; only a test is missing.
  - Probe `probes/q5/n1`: `struct S { int m = (` followed by `#include "t.inc"`, where t.inc holds `1); } __attribute__((aligned(sizeof(g(1)))));`. Clang shows `alignof(S)` is 4 in A and 8 in B.
  - Under the mutant, the `t.inc:1:37` node is charged to `S::m`, becomes unaccounted and refuses `S::m`. The baseline correctly puts it in `S` as `sema_resolved_lookup`.
  - Add n1 as a test, and correct the claim in `.build/impl-122-fr3/mut_table.md`.
- **SF2. Mutant Y8 survives every test and is observable** (`reach.rs:2247-2262`, the guard `&& pick_tightest(...).is_some()` in the macro loop).
  - Probe `probes/q5/n4`: `#define HEAD(n) struct n : Bx<decltype(f(1))> { int m = 1;` then `HEAD(S) };`. Under Y8 the base-clause node gets no unit and the whole TU is refused (7 units).
  - Add n4 as a test.
- **SF3. Four mutants that loosen the soundness rules are killed only by the blessed count table** (`tests/reach.rs:244`): O2, MF2-nosite9, MF2-site9-anyunit and my Y1.
  - On the gate they only move 2–4 nodes between classes, so unaccounted stays 0, and no probe shows a wrong answer. Site-9 is currently defence in depth behind P1 ("both unowned").
  - A re-bless would let them through silently. Add named classification tests, or make the gate print the moved nodes.
- **SF4. Structured-binding lookups in template members are over-refused even with Rule 13 on** (the 12 `<format>` nodes, Q4). This is a Slip gap that needs Kiln #1.
- **SF5. A broken locator refuses the TU with no named cause.** It falls back to the generic `spelling/unreached` (`reach.rs:2145`, `:2248`, `apply_net` at `:588-620`). Add a distinct cause such as `reach/locator-broken` with its own counter, like `REACH_NO_EXTENTS`.

## Notes

- **N1. Site-9 can credit a change to `<order>` or an enclosing unit instead of its owner.** In `probes/q1/o1`, the owners `g1<int>(int)` and `G6<int>::f()` stay equal while `<order>::<operands>` and `G6<int>::<operands>` change. The change is digested, but a pair where `<order>` is expected to change would hide it. Y2 shows the `<order>` arm carries 19 gate nodes.
- **N2.** `locate_rows` walks 8 include levels outward (`reach.rs:2266`) while `include_chain` allows 64 (`:2384`). It fails closed; use one constant.
- **N3.** The `qualified_lo` site-9 record (`operands.rs:1495-1497`) is dead for ULEs: a ULE's location is the name, not the qualifier (`probes/q5q`). Since this record can only add acceptance, drop it or test the case that needs it.
- **N4.** Y5 (site-9 recorded inside a dropped stream) is likely equivalent: every dropped walk starts from `take_unit()` with operands off, the same argument as R11 at `operands.rs:337-344`. Keep the guard.
- **N5.** Y6 (fold key ignores the inclusion) is not observable: an unreached fold is itself audited and refused.
- **N6.** An `#include` inside a macro argument (w4) and a variable template with two declarators (me7) are rejected by clang, so they were not run under Kiln.

## Status of re-check c items

| Item | Status | Evidence |
|---|---|---|
| MF1 | closed | lib tests build and pass |
| MF2 | closed | e12a/b/c/e/f/g, m5 and m5b refused with Rule 13 off and the net on; `fr3_mf2_converted_arg_lookup_refused_without_rule_13` kills MF2-undoP1 |
| MF3 | closed | per-inclusion pieces; probes w1–w7 route correctly; tests kill O7 and MF3-* (except SF1) |
| SF1 | closed | both pending `expect.txt` files have `added f(long)` |
| SF2 | closed | `spec/digest-kinds.md:1626-1640` |
| SF3 | closed | `fr3_sf3_owner_instantiation_not_within_owner` kills O5 |
| SF4 | closed | `REACH_NO_EXTENTS`, `fr3_sf4_no_extents_is_its_own_cause` |
| N1 | closed | docs cite the `s1_q4g` unit test |
| N2 | addressed | RSS table at `spec/landed/digest/WP-122.md:172-186` |
| N3 | closed | `worker.rs:581-597`, `test_root()` |
| N4 | not re-checked | |

## Answers

**Q1 (MF2).**
- **e12a–g and all of re-check c's probes:** `WRONG=none` in every mode. With Rule 13 off and the net on, all are refused except e12d.
- **Is site-9 sound?** I found no false acceptance. The pair you asked for (entry in an enclosing unit, owner's meaning changes, owner stays equal) is o1. The change is digested in `<order>` or `G6<int>::<operands>` (N1).
- **One pair per orphan class:** all are digested with no refusal, each lookup classed `sema_resolved_lookup` through site-9.
  - noexcept: o1, and o1b for a friend (`FN::<operands>`)
  - declarator qualifier: o2 (`Q<4>`/`Q<1>` added and removed)
  - `_BitInt` width: o3 (`bi`)
  - placeholder constraint: o4 (`::<operands>`)
  - explicit-instantiation template-id: o5
  - destructor name: o6 (`dtor()::<operands>`)
  - vector_size: o7 (`v4`, `gv`)
- **A macro argument used twice** gives distinct locations, with no false acceptance (q1m).
- **e12j and e12k** (referent-only change in a forward declaration's noexcept) are accepted through site-9, and `g::<operands>` is CHANGED.
- **e12d: "reported but not refused" is right.** Clang rejects a forward declaration whose noexcept differs from the definition's. The definition's noexcept, which is read, carries the same change. These units report it:
  - the template's main unit
  - `::<operands>`
  - `g<int>(int)::<exception_spec>::<operands>`
  - `u` and `X<&f>`

**Q2 (MF3).** m5 refuses `template … ns::g` and m5b refuses `ns::S`. Every case routes to the right unit:
- across three files (w1, w2): `ns::S`
- a header included twice (w3, w3b): `S1` and `S2`, one per inclusion
- an `.inc` in the middle of a declarator (w5) and a body in an `.inc` (w6)
- a tail in a header included twice (w7): `ns::S` and `ns::S2`

`#include` inside a macro argument is invalid in clang. A broken locator refuses the whole TU but with no named cause (SF5).

**Q3 (declarations of several entities).**
- **Ties refuse exactly the tied entities:**
  - me1 (`int a=f(), b=g();` shape) and me2 (macro) refuse `C::g()` and `C::h()` with their `::<operands>`, but not `k`, `z` or `C`.
  - me3 (`struct S{} s1,*s2;` shape) refuses only `O::S::m()`.
  - me4 refuses only the own part (`C::h`).
  - me5 and me6 refuse nothing.
- A variable template with two declarators is invalid.
- **Over-refusal from ties:** 0 on the gate (`net_refusals=0`) and 0 on bits/stdc++.h. Its 4 refusals are the 3 units with unaccounted nodes plus one inherited `::<operands>`.
- **Explicit instantiations:** ei1 (`extern template` before the definition) has no unreached nodes. In ei2–ei4 (after the definition, before it, a member of a class template) the lookups go to the pattern. Their remaining refusals with Rule 13 on are SF4, because those probes use a structured binding.
- **Per-inclusion fold keys:** fo1 (a fold in a header included twice) is fine.

**Q4 (`<format>` structured bindings).** The nodes are `format:528:12/17`, `545:9/14` and `3996:12/17`, each in two instantiations, all from `auto [__v, __ptr] = __format::__parse_*(...)`.
- **Cause:** the tuple-like `get<I>` lookups are built in the instantiation. Their reached replacements belong to instantiation copies, so `same_exact_owner` rejects them for the pattern (the M2 rule). PatternCopySameLoc does not apply because the pattern has no such node.
- **It is a Slip gap that needs Kiln #1, and none is a wrong answer.** In sb1 and sb2, clang proves `C<int>::f(1)` is 1 in A and 100 in B. With the net off, `C<int>::f(int)::<definition>` is CHANGED.
- sb3 (non-template) and sb4 (non-dependent decomposition) are accepted.

**Q5 (mutants).**
- **FR3's claims:**
  - RB8 and F-skipbody are confirmed equivalent (`reach.rs:2150-2232`): every entity with a `<definition>` unit is skipped there, and the body lies inside the `full` pieces.
  - F-S3a is confirmed equivalent: `NoOwner` is exactly `owner == None`, and site-9 returns false for `None`.
  - MF3-no-inner-pieces is refuted (SF1).
- **The 5 killed only by the gate:** `reach_gate_all_pairs` is deterministic (results re-zipped by index, BTreeMap buckets) and runs in the default `cargo test`, not ignored.
  - O4 and P2 fail on real unaccounted nodes (12 and 2).
  - O2, MF2-nosite9 and MF2-site9-anyunit fail only on the blessed table (SF3).

**Q6 (regressions, clean tree).** All pass:

| Suite | Result |
|---|---|
| `slip_digest --lib reach::` | 48 ok |
| `--test reach` | 10 ok |
| `--test written_on_off` | 8 ok |
| `--test differ` | 7 ok |
| `--test equal` | 7 ok |
| `slip_cli --lib worker` | 10 ok |
| `--test pitfalls` | 21 ok |

The flaky `counterfactual_oracle_*` test did not fail.

## Mutation table

42 mutants on 65bad21e: FR3's 34, which include re-check c's survivors, plus my 8 (Y1–Y8). Each ran `--lib -- reach::` and `--test reach`, plus the probe judge for the site-9 and locator mutants. Each mutated file was reverted with `git checkout --`.

| ID | Result | Killed by (lib = `reach::tests::`) |
|---|---|---|
| RB1, RB9 | killed | lib `s2_rb1_and_rb9_…` |
| RB2, RB7 | killed | their `s2_rb*` lib tests, gate |
| RB8 | survives: equivalent (confirmed) | – |
| F-M2 | killed | 3 lib tests, gate |
| F-M3 | killed | lib `adv_m3_…`, `r10_net_fails_closed_for_any_unit` |
| F-S3a | survives: equivalent (confirmed) | – |
| F-S3b | killed | 2 lib tests, gate |
| F-macro | killed | 2 lib tests |
| F-skipbody | survives: equivalent (confirmed) | – |
| O1 | killed | lib `adv_s3_…`, gate |
| O2 | killed (table only) | gate (SF3) |
| O3, O6 | killed | 2 lib tests each |
| O4 | killed | gate (12 unaccounted) |
| O5 | killed | lib `fr3_sf3_…` |
| O7 | killed; 3 of my probes wrong under it | lib `fr3_mf3_pieces_below…`, `fr3_mf3_split_extent…` |
| O8 | killed | lib `adv_m2_m3_nested_anon…`, gate |
| P2 | killed | gate (2 unaccounted) |
| MF2-undoP1 | killed | lib `fr3_mf2_converted_arg…`, gate |
| MF2-nosite9, MF2-site9-anyunit | killed (table only) | gate (SF3) |
| MF3-cross-nothing | killed | 3 lib tests |
| MF3-no-outer-pieces | killed | lib `fr3_mf3_pieces_below…` |
| **MF3-no-inner-pieces** | **survives; observable** | none (SF1, probe n1) |
| MF3-fallback-nothing, MF3-broken-ignored | killed | lib `fr3_mf3_unrecordable_extent…` |
| MF3-key-by-file | killed | lib `fr3_mf3_rows_are_per_inclusion…` |
| SF4-no-extents | killed | lib `fr3_sf4_…`, `locator_no_fallback…` |
| BODY-EI | killed | lib `fr3_explicit_instantiation_body…` |
| OWN-OFF | killed | lib `fr3_multi_entity…` |
| TIES-LOCATOR | killed | lib `fr3_multi_entity…`, `fr3_shared_part…` |
| TIES-NET | killed | lib `fr3_shared_part…` |
| Y1: site-9 accepts any unit's entry at the location | killed (table only) | gate (SF3) |
| Y2: site-9 `<order>` arm removed | killed | gate (19 unaccounted) |
| Y3: site-9 checks the owner only, no lexical chain | killed | lib `adv_s3_…`, gate |
| Y4: `qualified_lo` not recorded | survives: dead for ULEs | N3 |
| Y5: site-9 recorded in dropped streams | survives: likely equivalent | N4 |
| Y6: fold key ignores the inclusion | survives: not observable | N5 |
| Y7: `locate_rows` without the `#include` fallback | killed | lib `fr3_mf3_split_extent…`, gate |
| **Y8: macro rows taken with no covering row** | **survives; observable** | none (SF2, probe n4) |

## Kiln findings (standalone reproductions)

**K1. Kiln does not check an unqualified friend class template's head against its target's, and keeps no FriendForm row for it.** Kiln accepts this with 0 errors with `-DB`. Clang rejects it ("requires clause differs in template redeclaration"). This is the root of G.

```cpp
void f(long);
template <class T> struct O {
  template <class U> requires requires(U u) { f(u); } struct In;
#ifdef B
  static void f(int);
#endif
  template <class W> struct S {
    template <class U> requires requires(U u) { f(u); } friend struct In;
  };
};
O<int>::S<char> inst;
```

At pin 040bc36bf, `kiln_sema/src/class/friend.rs:1027-1041` records a row only for a qualified friend. The ask: record a `FriendFormKind::Class` row with heads for the unqualified form too, and check head equivalence against the class template it finds.

**K2. Structured-binding `get<I>` lookups are built in the instantiation with no origin** (the known Kiln #1; the cause of Q4). The ask: mark them as built from the pattern's `DecompositionDecl`.

```cpp
namespace std { template <class T> struct tuple_size; template <unsigned long I, class T> struct tuple_element; }
namespace lib { struct P { int a; long b; };
template <unsigned long I> constexpr auto get(const P& p) { if constexpr (I == 0) return p.a; else return p.b; } }
template <> struct std::tuple_size<lib::P> { static constexpr unsigned long value = 2; };
template <> struct std::tuple_element<0, lib::P> { using type = int; };
template <> struct std::tuple_element<1, lib::P> { using type = long; };
constexpr lib::P make(int i) { return lib::P{i, 2}; }
template <class T> struct C { static constexpr int f(T t) { auto [v, w] = make(t); return v; } };
int u = C<int>::f(1);
```

The orphan `get` lookups sit at the binding names, and their replacements belong only to `C<int>::f`.