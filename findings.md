Writing `findings.md` was refused: the harness blocks report files from subagents, as it did for review C. The full findings are below.

# WP-180 fix round 3: independent re-check (review D)

Head `9cefb68a` (FR3 `cf8c51a6..02694bb0`, with main `c0185a18` merged). Worktree `slip/.worktrees/rev-180d`, detached at that head; Kiln at its pin.

## Verdict: do not merge as trusted base yet

FR3 closes everything re-check C raised: WA-C1 and WA-C2 as classes, MF-C1, and SF-C1 to SF-C5. Across 29 new fixtures and 15 Rust probes, the macro walk gives the right answer every time except one case, which is undefined behaviour.

Two wrong answers remain:
- **WA-D1 (must-fix), caused by the deferral ruling.** The run says **`Verified`** in both orders for a type the dependency was compiled against.
  - A read-only dependency header skips its `#include` of an owned header because an owned feature macro is defined.
  - The only observer that includes it has no key a rule matches, so its causes are dropped.
  - The dependency's own build includes the owned header and bakes in the moved type.
  - The §3.4 premise ("no rule matches a key of this TU") is false *because of* the skipped group it is meant to guard.
- **WA-D2 (should-fix, low realism).** A `_Pragma("push_macro")` and an influenced `#ifdef` both sit in a macro argument.
  - The stream places the push before the `#ifdef`, so it is not influenced, and the verdict is determinate `made`.
  - The standard makes directives in macro arguments undefined behaviour; clang accepts them and warns under `-Wembedded-directive`.

## Wrong answers

### WA-D1. The deferral drops the only observer that sees the skipped dependency inclusion

**Reproduction.** Shape as in `ownership_observers.rs`. The ownership is `RO`: `dep/` is read-only and everything else is owned. The rule is `old => fresh`.
```
own/user_types.h (pre)  #ifndef Y_H / #define Y_H / namespace old   { struct UserData { int v; }; } / #endif
                 (post) ... namespace fresh { struct UserData { int v; }; } ...
dep/dep.h               #ifndef DEP_NO_Y
                        #include "../own/user_types.h"
                        namespace depns { void consume(old::UserData*); }
                        #endif
                        namespace depns { void other(int); }
u0.cpp (pre)            #include "own/user_types.h" / int user0(old::UserData* p) { return p->v; }   (post: fresh::)
u2.cpp                  #define DEP_NO_Y 1 / #include "dep/dep.h" / int user2() { depns::other(1); return 2; }
```

**Results.**

| Shape | Order u0, u2 | Order u2, u0 |
|---|---|---|
| x1c (above), head | u0 Verified, u2 Verified, **run Verified** | **run Verified** |
| x1 (without `consume`), head | **run Verified** | **run Verified** |
| x1c, mutant D_nodefer (FR2 behaviour) | u2 `Mismatch [Indeterminate <order>]`, run NotVerified | run NotVerified |
| x1b (u2 also declares `namespace old { int user2(); }`) | run NotVerified | – |

**clang.**
- `u2.cpp` passes `-fsyntax-only`, and `-E` shows no `UserData`.
- The dependency's own TU (`#include "dep/dep.h"` plus `void depns::consume(old::UserData*) {}`) passes `-fsyntax-only`, and `-E` shows `void consume(old::UserData*)`.
- So the dependency's binary has `depns::consume(old::UserData*)`, and moving `old::UserData` breaks it.

**Why.**
- Only u2 includes `dep.h`, so u2 is the only witness.
- The skipped group hides `user_types.h`, which is the only part of u2 a rule could match.
- `rule_matched` therefore stays false, and `run_decided` drops the pending `ownership/skipped-group-reads-owned-macro` (`walk.rs:1050`, `1085-1101`).
- u2's digest obeys §3.4, but the verdict is wrong: ownership soundness belongs to the run, not to one TU.

**Proposed fix.**
- Keep §3.4 per digest, and carry the dropped skipped-group finding outside the digests, for example `Output::ownership_pending: Option<(cause, opener)>`.
- In `slip_cli` verify, make the run NotVerified (or Indeterminate, with the opener located) when any observer has that finding and the table is non-empty. `inert.rs` stays green because the digests do not change.
- Alternatively, amend §3.4 with an ownership exception and accept the 16 inert over-refusals.
- Pin x1 and x1c in both orders.
- Until it is fixed, name this class in §2.1, §8 and §9.2.

### WA-D2. A `_Pragma` in a macro argument is placed at the invocation, before a conditional in the same argument

**Fixture** `zz_d07b-pragma-in-macro-arg-infl` (Listed `dep.h`, `dep_cfg.h`):
```
a.cpp:     #define NS legacy / #include "y.h" / #include "dep_cfg.h" / #include "dep.h" / int u(legacy::CondY* p) ...
dep_cfg.h: #define DEP_WANT_Y 1
dep.h:     #define DEP_ID(...) __VA_ARGS__
           DEP_ID(
           #ifdef Y_H
           _Pragma("push_macro(\"DEP_WANT_Y\")")
           #endif
           )
           #undef DEP_WANT_Y
           #pragma pop_macro("DEP_WANT_Y")
           #ifndef DEP_WANT_Y
           #include "y.h"
           #endif
```

**Results.**
- Head gives determinate `made acme::CondY`.
- **clang, observer:** the group is skipped.
- **clang, the dependency's build:** it warns "pop_macro could not pop", and the group is entered, so `y.h` is included.
- `-Wembedded-directive` warns that the embedded directive is undefined behaviour.

**Cause.** `place_items` (`inclusions.rs:597-601`) places every item at `sm.expansion_loc(loc)`. A `_Pragma` from a macro argument therefore lands at the `DEP_ID(` invocation, before the `#ifdef`.

**Fix (fail closed).** In `build_stream`, set `unordered` when a stack, define or undef item at a macro location has an invocation range that contains a Cond item. Or place `_Pragma` stack events from arguments at their spelling location. Pin d07b.

## Must-fix
- **MF-D1 = WA-D1** (`walk.rs:1050`, `1085-1101`, and the run verdict in `slip_cli`).

## Should-fix
- **SF-D1 = WA-D2** (`inclusions.rs:597`, `776`).
- **SF-D2. The only guard is a `debug_assert` in `Walk::note_match` (`walk.rs:951-961`).**
  - After `rule_decided.set(true)` (`walk.rs:1085`), two things still run:
    - `owned_lists::lists` (`:1117`), under the empty table only;
    - the caller's closure `f` (`records::collect`, `trace`, `spelling`, `query`, `local`).
  - In release, a first match there would be silently ignored.
  - **Fix:** a release `assert!`, so the shard fails closed. `f` is `FnOnce` and cannot be re-run.
- **SF-D3. `map_unit_owned` (`map.rs:68-97`) silently returns empty owned lists when the unit has no preprocessing record.**
  - The `owned/no-inclusions` taint comes after `apply_taints`.
  - On `APFloat.cpp` the lists are `(0, 0)` without the record and `(39, 65)` with it, with no error.
  - The CLI now sets the record (`worker.rs:323`; mutant M_pp is killed by `wp172_*`), but the function is `pub`.
  - **Fix:** return `Some(Err(..))` when `unit.inclusions()` is `None`, and test it.
- **SF-D4. Mutants that only my probes kill, or that nothing kills.**
  - **M_stolen** (`macro_walk.rs:282`) is killed only by `zz_e09-ro-push-owned-pop-unmatched-ro-pop`:
    - shape: read-only `#define DEP_V 1` plus `push_macro`, an owned `pop_macro`, a read-only `#undef`/`#define DEP_V 2`, a read-only `pop_macro` with nothing to pop, then `#if DEP_V == 1 / #include "y.h"`;
    - clang: the group is skipped in the observer and entered in the dependency's build;
    - head refuses it correctly. Adopt e09.
  - **M_ns_dep_note** (`rule_use.rs:296`) and **M_mapkey_note** (`keys.rs:396`) survive everything. D_nodepnote is killed only through `unmapped`. Pin a TU where each route is the only one, or document that they are redundant.
- **SF-D5. Unknown-slot items do not set `unordered` (`inclusions.rs:776`).** That is fail-open, probably unreachable. Set `unordered` when the Unknown slot holds a stack or undef event.

## Notes
- **N-D1.** c3u survives, as FR3 says. I found no reachable unvisited slot. Keep it named, or add a synthetic test.
- **N-D2.** c7 at the static check alone (`owned.rs:1430`) is equivalent, because the walk's `file_nonro` (`:1477`) still counts rebuilt definitions. With both sites mutated (c7 + c7b), u01 kills it.
- **N-D3.** The four remaining non-`skipped-*` indeterminate fixtures are W1. Each comes from its own tainted shape: the `#else` arm of `#ifdef POST` in a tainted owned header. They are not the rule-2 device.
  - `observers/s17-direct-first`;
  - `dependency-built-against-owned-eh-direct-first` and `...-type-direct-first`;
  - `generated-inc-after-direct`.
- **N-D4.** Thread-local "after `apply_taints`" flags leak across nested walks and walks built outside `run_decided`: a first trace with them gave about 4,700 false positives. `late_tests` is safe only because it resets them in `start()`.
- **N-D5.** No status 137 and no `capped-run` kills.
- **N-D6.** The flaky `records::tests::counterfactual_oracle_toggles_beyond_16` failed once in the instrumented `--lib` run. Rerun alone on clean source, it passed.

## Status of re-check C's items

| Item | Status |
|---|---|
| WA-C1 | **Closed.** r07, r07b and r07c are refused, and the cross-TU launder is NotVerified in both orders. 22 of my 23 Q1 variants are right; the exception is d07b (WA-D2). |
| WA-C2 | **Closed.** s01b, s02b and s02d are refused, and the controls are right. All 8 e* variants are right. |
| MF-C1 | **Closed** (Q4). |
| SF-C1 | **Closed.** §2.1 (iii) and §9.2 (b) cover both sides and `-U`. K1 and K2 are pinned; K3 and C3 to C6 are refused. |
| SF-C2 | **Closed.** c6 is killed by the `_u2` test, and c7 by u01 (N-D2). |
| SF-C3 | **Closed.** It is stated in §2.1 (v) and §9.2 (d), H2 is pinned, and R_sfc3 is killed. |
| SF-C4 | **Closed.** The 28 expect files are reverted: the diff drops 28 `indeterminate <order>` lines and 28 device comments. The switch is now `B=1` / `POST=1` on the command line (`tests/common/mod.rs:670-701`). See N-D3. |
| SF-C5 | **Closed.** t01 and t02 are in §9.2 (e). |
| §9.2 overclaim | **Mostly closed.** WA-D1 and WA-D2 are not named. §8 (`verify.md:3180-3189`) says S17 direct-first "is addressed per observer ... subject to the named limits", which WA-D1 contradicts. |
| N-C1 to N-C4 | n8 and F_earlier are killed. c1 is now killed by v14. r03 is conservative, as before. |

## Q1. WA-C1 as a class

Each shape was checked with clang: `-fsyntax-only`, plus `#warning` or `-E` to see the group skipped in the observer and entered in the dependency's build.

| Probe | Shape | Head | Right? |
|---|---|---|---|
| r07, r07b, r07c | launder through a read-only define, include or undef | refused | yes |
| cross-TU launder | both orders | NotVerified | yes |
| d01 | influenced define, skip in a later dep2.h (influence leaves the stack) | refused | yes |
| d01b | influence inside an included header, skip in the parent | refused | yes |
| d01c | influenced inclusion defines, skip in a sibling | refused | yes |
| d02, d02b | `__has_include && !defined(X)`, `!defined X` | refused | yes |
| d02c, d02d | influencing `#if` is `__has_include && defined(owned)` or `a \|\| owned` | refused | yes |
| d03 | influenced name read in a later `#elif` of another chain | refused | yes |
| d03b | `#elif` not evaluated after `#if 1` | determinate | yes |
| d03c | `#else` after a taken influenced `#ifdef` | refused | yes |
| d04 | influenced first inclusion (guard); dep2.h then includes it itself | **refused** | over-refusal |
| d04b | clean first inclusion, then an influenced one (limit iv) | determinate | named limit |
| d04c | `#pragma once` form of d04, in one dep.h | **refused** | over-refusal |
| d04d | `#import` under influence | refused | yes |
| N1, N2, N3 | `#include_next`: influence in the next header, an influenced `#include_next`, external guard | refused | yes |
| d06, d06b | `#line` inside, or between, the influence and the skip | refused | yes |
| d06c | `#pragma once`, `system_header` and `diagnostic` in an influenced inclusion | refused | yes |
| d07 | influenced `_Pragma` push from an expansion, read-only pop | refused | yes |
| **d07b** | `_Pragma` push in a macro argument | **determinate** | **no (WA-D2)** |
| d07c | owned pop through an owned macro expansion | refused | yes |
| d08, d08b | 20-level read-only derivation, in one file and across 20 headers | refused | yes |

## Q2. WA-C2

| Probe | Head | Right? |
|---|---|---|
| s01b, s02b, s02d | refused | yes |
| s01 and s02c refused; s02 and s03 determinate; axis 2 | as pinned | yes |
| e01: push a cleared name, owned redefine, pop | refused | yes |
| e01b: owned undef, then a read-only push/define/pop restores undefined | refused | yes |
| e04: cleared, then a read-only define only inside a skipped group | refused | yes |
| e06: owned push, read-only define and push, owned pop steals it | refused | yes |
| e07 (control): read-only push, owned undef, read-only pop restores | determinate | yes |
| e08: alternating owned undef and define | refused | yes |
| e09: unmatched read-only pop after a stolen push | refused | yes |
| owned `#undef` reached through an expansion (d07c, C6 `-include`) | refused | yes |
| C1 `-U -D` | `fixed` (group taken) | yes |
| C2 `-D -U` plus owned define and undef | determinate, the same in both builds | yes |
| C3 to C6 | refused | yes |
| K1, K2 | determinate | named limit |
| K3 | refused | yes |
| e05 (observers): cleared in one TU, not the other | u1 Mismatch, u2 Verified, run NotVerified, both orders | yes |

## Q3. The deferral
- **Unmapped or unnoted keys.**
  - `map_traced` is reached only through `Walk::map_rule_traced` (`walk.rs:935`).
  - `matching` is called only by `note_key`.
  - The other table calls (`produces`, `refused`) decide no match.
  - So no route asks the table without noting it. The hole is semantic (WA-D1), not a missed note.
- **Late first match.**
  - I traced `note_match` with a per-walk flag across these suites:
    - `slip_digest`: `rules`, `inert`, `owned_lists`, `--lib`;
    - `slip_cli`: `rebuilt`, `ownership_observers`, `owned_lists`, `pitfalls`, `verify`.
  - The only late first match, and the only rerun, is `late_tests` (a). No real source reaches the fallback, so the claim holds over these suites.
- **Rerun equals the early walk.** I added a runtime HIDEALL switch: every match before `apply_taints` in every walk is held back and replayed after it, so the rerun runs everywhere. The results were identical to the unmutated run over:
  - `slip_digest`: `rules`, `inert`, `owned_lists` and the zz probes;
  - `slip_cli`: `rebuilt`, `ownership_observers` and `owned_lists`.
- **`note_key` on dependency keys** fails closed through `unmapped`. M_unmapped_note is killed by 56 dirs and 4 tests. The `in_dep_view` and `map_key`-else calls are untested (SF-D4).
- **The release guard** is only the `debug_assert`; that is a should-fix (SF-D2).
- **Variant (c)** passes, but only because u1 also witnesses the shared header. When the non-matching TU is the only witness, the answer is wrong (WA-D1).

## Q4. MF-C1 cost (debug build)

| Probe | `from_record` | Digest |
|---|---|---|
| G2 n=1000 | 4.8 ms | – |
| G2 n=4000 | 19.5 ms | 4.0 ms |
| G2 n=12000 | 64 ms | 10.8 ms |
| G3: 250 / 1000 / 3000 inclusions | 2.2 / 8.8 / 28 ms | 15 / 55 / 163 ms |
| X1: 10,000 names, each defined and undefined 10 times | 256 ms | 44 ms |
| X2: 100k interleaved conditionals | 595 ms | 84 ms |
| X3: 10k cleared names | 41 ms | – |
| X4: include depth 150 | 30 ms | – |

- G2 parse took 22 / 61 / 178 ms for n=1000 / 4000 / 12000; FR2 took 38 s for n=4000. X1 parses in 935 ms.
- Growth is linear. `tu_loc_chain` and `is_before_in_tu` are gone, `inclusion_of` is a binary search, and there is one sort per slot.
- `from_record` is O(n log n).

## Q5. Spec
- **§2.1 rule (2)** (`verify.md:367-466`) names limits (i)–(v): unparsed bodies; q14; command-line or predefined definitions and `-U` on either side; a read-only definition taken as present wherever it is made; header units behind `UnitInfo/imports`.
- **§9.2** (`:3626-3711`) names (a)–(e), and **§8** (`:3180-3189`) refers to them.
- **The code matches each limit:**
  - K1 and K2 are determinate, while K3, C3–C6 and V11b are refused;
  - d04b and v13 are determinate;
  - H1, H2 and H2b are indeterminate only through `UnitInfo/imports`;
  - q14, t01 and t02 are refused.
- **Remaining overclaim:** WA-D1 and WA-D2 are not named.
- **SF-C4:** see the table above and N-D3.

## Q6. `pp_record`
- **Where it is on:**
  - verify `post_walk`, the loop path, `overlay_again` and `post_again` (`verify_job.rs:320`, `394`, `551`, `683`);
  - declare's records, facts and walk;
  - the worker's map shard (`worker.rs:323`).
- `slip_script` uses `EVERY_FILE` only in tests, and there is no `slip migrate` in this tree.
- **Without the record:**
  - under rules, `owned/no-inclusions` makes it indeterminate, which is fail-closed;
  - under the empty table (`map_unit_owned`), every file is read-only and the owned lists are silently empty (SF-D3). No verdict can be determinate from it, but the answer to "what is owned" is wrong.
- **Cost** on `APFloat.cpp`, debug build, 3 rounds:
  - parse: 5.97 / 6.04 / 6.38 s off, and 6.34 / 6.35 / 6.25 s on, about +3% and within noise;
  - owned walk: about 6.1 s either way;
  - lists: `(0, 0)` off and `(39, 65)` on.

## Q7. Mutation table

All mutants used one `ZZ_MUT` runtime switch, reverted with `git checkout`. The run against each mutant was:
- `slip_digest`: `rules`, `owned_lists`, `--lib late_tests`, and `inert` for the D_* and M_*note mutants;
- `slip_cli`: `rebuilt`, `ownership_observers` and `owned_lists`, plus `ownership_fold`, `stages` and `args` for M_pp.

| Mutant | Change | Killed by (non-zz) |
|---|---|---|
| n1 | main-file opener not recorded | `wp180_fr2_sf1_e3_tainted_main_file` |
| n7 | NotEvaluated not skipped | `skipped-elif-not-evaluated`, axis 2 |
| n8 / F_earlier | earlier branches' reads forgotten | r03, r06b, s04, `wa1_wa2_wa3`, axes 1, 2, 4, 5, 6 |
| F_wa1drop | rule (2) dropped | 41 dirs and many tests |
| F_mf2seed | header import not a seed | `probe_d`, axis 6 |
| F_undef | an undefined name never a hit | 10 dirs, 3 tests |
| F_compound | exempt-self skips the walk | v15 |
| F_tainted_import | tainted import site not tainted | axis 6 |
| c1 | exempt without taint | v14 |
| c2 | any owned undef clears | v09b, axis 2 |
| **c3u** | `unordered` answers no | **survives** (N-D1) |
| c4 / c5 | read-only file / chain test dropped | 38 dirs / 3 dirs and 3 tests |
| c6 | read-only main file not checked | `_u2` |
| **c7** | rebuilt not counted (static site) | **survives alone** (equivalent, N-D2); c7 + c7b killed by u01 |
| c8 | `chain_ro` ignores `prev` | axis 2 |
| R_wac1 | taken-group influence dropped | 13 dirs, late_tests, cross-TU, (c) |
| R_wac1_elif | influence not carried to `#elif` | v04 |
| R_wac1_inc | inclusion under influence not influenced | r07b, v02 |
| R_wac1_ctx | built-in, Unknown or main as read-only context | v13 |
| R_wac2_roundef | read-only `#undef` resets `cleared` | v16 |
| R_wac2_owndef | owned `#define` resets `cleared` | s01b, s02d, v09, v12b |
| R_wac2_pop | every pop faithful | v06, v07, v12d, axis 2 |
| R_sfc1 | definitions with no file owned | 28 dirs, 2 tests |
| R_sfc3 | header-unit key not `UnitInfo/imports` | H2 test |
| D_nodefer | no deferral | inert, both late_tests, (c) |
| D_nofallback | no re-run | late_tests (a) |
| D_nolate | late matches not noted (per-walk flag) | late_tests (a) |
| D_nodepnote | `note_key` a no-op | 6 dirs, `wp146_joins`, `s17_cross_tu_skip_tainted_stage3` |
| D_opener | opener not kept | 16 tests |
| M_pp (mine) | `--owned` without `pp_record` | `wp172_map_task_files_errors_and_cache`, `wp172_parse_owned_inert_and_section_43` |
| **M_ns_dep_note** (mine) | `in_dep_view` not noted | **survives** (SF-D4) |
| M_unmapped_note (mine) | `unmapped` not noted | 56 dirs, 4 tests |
| **M_mapkey_note** (mine) | `map_key`'s else branch not noted | **survives** (SF-D4) |
| M_infl_def (mine) | `#define` not influenced | 9 dirs, late_tests, cross-TU, (c) |
| M_taint_read (mine) | `tainted` ignored on read | v06, v07, v12d |
| **M_stolen** (mine) | stolen pushes not counted | **survives the suite**; killed only by zz_e09 (SF-D4) |
| M_push_nonro (mine) | push saved as read-only | v06, v09b, v12d |

Not re-run: R_mfc1 (Q4 covers it) and R_sfc4 (SF-C4 was checked directly).

## Q8. Regressions

On unmodified head, all pass:

| Target | Result |
|---|---|
| digest `rules` | 45 ok |
| digest `--lib` | 364 ok, 4 ignored |
| `inert` | 8 ok |
| kiln `--lib` | 36 ok, 1 ignored |
| kiln `snippet` | 14 ok |
| cli `rebuilt` | 26 ok, 1 ignored |
| cli `ownership_observers` | 44 ok |
| cli `pitfalls` | 21 ok |

## Over-refusal count
- **New: 2.** d04 and d04c. In both, the dependency's own build defines the macro too, so determinate would be right.
- **Already named and accepted: 9.** t01, t02, q14, q15, and the W1 p01, p01b, p03, p06 and p11.
- **Conservative, as before: 1.** r03.

## Kiln findings
None. The d07b misordering comes from Slip's placement at `expansion_loc`, not from Kiln.

## Files
Everything is under `/Volumes/AgentWork/slip-helper/.build/review-180/d/`:
- `probes/zz_*`: 29 rules fixtures.
- `gen/zz_review180d.rs`: the Rust probes, including the `pp_record` cost probe.
- `gen/zz_obs.patch`: x1, x1b, x1c and e05 for `ownership_observers.rs`.
- `gen/mk.py` and `gen/check.sh`: the fixture generator and the clang checker.
- `mut/switch*.py` and `mut/switch.all.applied.patch`: the mutation switch.
- `mut/drive*.sh` and `mut/summ.py`: the mutant runners and summariser.
- `mut/rt*/` and `logs/`: the logs.

The worktree's `git status --short` is empty. `/build/slip-helper/zz-180d` and the `zz180*` directories under the target tree's `tmp/` are removed.