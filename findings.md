**Re-check e of WP-180 fix round 4 (head `abb1dc8ea`, worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d`)**

## Verdict

**Merge as trusted base: yes.**

- MF-D1 is closed as a class. Every consumer of a verdict reaches section 44 through `Report`. No probe of mine, in either observer order, gave a wrong answer in the class.
- The merge with main `7f690eccf` is correct.
- The only wrong answer I reproduced is named limit (iii), command-line `-D`. It was named before this round, so it is not a regression. But it gives `state verified` end to end through `slip rename` in the migration's own setup. It needs an operator decision and a tracked follow-up package (Q2).
- Three should-fix items are test pins. Two of my mutants are killed only by my `zz` probes.

## Wrong answers

**WA-E1: named limit (iii), already pinned as that limit.** A determinate run for code the dependency compiles differently.

Tree:
- `src/h.h`: `#pragma once / int f(int);`
- `src/a.cpp`: defines `f`.
- `src/dep/dep.h` (read-only): `#ifndef DEP_NO_F / #include "../h.h" / inline int dep_call() { return f(1); } / #endif / int dep_other();`
- `src/b.cpp`: `#include "dep/dep.h" / int g() { return dep_other(); }`, with `-DDEP_NO_F=1` on its compilation database command.

Result:
- `slip rename f -> renamed --readonly src/dep` printed `verify: verified 2 ...`, `state verified`, exit 0.
- The same tree with `#define DEP_NO_F 1` in `b.cpp` instead prints `state not_verified`, an `ownership pending ... dep/dep.h:1:1` line, and `--write` is refused.

clang:
- `clang++-19 -std=c++17 -DDEP_NO_F=1 -fsyntax-only b.cpp` passes; `-E` shows no `f(1)`.
- The dependency's own build `dep_build.cpp` (`#include "dep.h"`, `dep_other() { return dep_call(); }`) shows `inline int dep_call() { return f(1); }` under `-E`.
- After the rename, the dependency's references to `f` are left behind and fail to link.

The observer form behaves the same: x1c with `-DDEP_NO_Y=1` (or `-DDEP_NO_Y`) on u2 gives u2 `Verified` and the run `Verified`, in both orders.

Probes: `zz_e_rename_witness_by_command_line_define` and `zz_e_q2_command_line_pair`, in `/Volumes/AgentWork/slip-helper/.build/review-180/e/probes/`. The C++ is in `.../e/cxx/rename_f` and `.../e/cxx/x1c_D`.

## Must-fix

None.

## Should-fix

- **SF-E1.** Nothing outside my probes pins that an observer with an unverifiable verdict still carries section 44.
  - Where: `crates/slip_cli/src/verify_job.rs:989-990` and `:1129`.
  - Mutant M5_only_det (the section dropped when the verdict is `Unverifiable`) is killed only by `zz_e_witness_unverifiable_still_carries`. That probe has no map shard, so the verdict is `Unverifiable` ("pre-image: no map shard"), yet section 44 is present.
  - Under the mutant the run is still not verified, but by the wrong route. The spec (§9.3, "facts about the post-image ... also when other observers are unverifiable") wants the pending entry itself to make it so.
  - Fix: move that probe into `ownership_observers.rs`, and add a run-level assert that the pending line is reported.
- **SF-E2.** Nothing outside my probes pins that the cause `ownership/skipped-group-in-tainted-file` is carried.
  - Where: `crates/slip_digest/src/owned.rs:1547` (`dropped_pending`).
  - Mutant M5_tainted_only (only skipped-group-reads-owned-macro causes carried) is killed only by `zz_e_tainted2_w1_dropped_and_carried`. No `rules` test or digest test kills it.
  - The shape: owned `own/x.h` is `#pragma once / #if DEP_WANTS_Y / #include "user_types.h" / namespace depns { void consume(old::UserData*); } / #endif`. Read-only `dep/dep.h` is `#define DEP_WANTS_Y 1 / #include "../own/x.h"`. u2 includes `own/x.h` and then `dep/dep.h`, and matches no key.
  - Unmutated: u2 `Verified [pending ...in-tainted-file own/x.h:2:1]`, run `NotVerified`, both orders.
  - clang: u2 passes; the dependency's build (dep.h first) enters the group, and `-E` shows `consume(old::UserData*)`.
  - Fix: pin it in `ownership_observers.rs`.
- **SF-E3.** No test outside my probes drives section 44 end to end through `slip rename` / `slip check` / `conclude::permits`, nor M2 under the real cause names.
  - `crates/slip_cli/tests/enumerate.rs:1650-1669` (`wp172_item10_incomplete_owned_lists_fail_closed`) still injects made-up counter names (`owned.missing_inclusions`).
  - My `zz_e_m2_real_pending_cause_through_declare` shows the real path works:
    - counters `map.owned.cause.unsupported.ownership.skipped_group_reads_owned_macro=1` and `map.owned.incomplete=1`;
    - `slip declare` exits 3 with "incomplete owned lists (causes: unsupported.ownership.skipped_group_reads_owned_macro)";
    - the control exits 0.
  - Fix: pin that probe in `enumerate.rs`, and `zz_e_rename_witness_pending_is_not_verified` (the WA-E1 tree with a source `#define`) in `rename.rs`.

## Notes

- **N-E1. Over-refusal at the run.** A translation unit that matches no rule, and has a read-only skipped group that read an owned macro, now makes the whole run not verified, even when the group hides nothing owned. This is by design (the ruling), and I could not measure its scale without a corpus run. In the migration nearly every LLVM translation unit matches the root rule, so I expect it to be rare.
- **N-E2. Misleading text on a refused run.** It prints `verify: verified 2 ...` and then `state not_verified`; the cause is only on the `ownership pending` line after the state. The `--write` refusal on stderr says "its state `not_verified` does not permit `--write`" without naming the cause (`crates/slip_cli/src/transform/report.rs:132` only).
  - Fix: name the count, for example "ownership pending 1", in the stderr refusal, or as a tally line before the state.
- **N-E3. Out of scope, already named.** A skipped group in an owned header whose condition reads a macro only the dependency's build defines (`-DDEP_BUILD`) gives a run `Verified`.
  - This is the named limit "Only analysed observers" (`spec/verify.md:3244`: "a branch of `#if` no observer takes ... not verified").
  - This was my first try at a probe for the tainted cause, `zz_e_tainted_cause_dropped_and_carried`. It was mis-shaped (`cfg.h` is not tainted), so it now only prints.
- **N-E4. The brief's `pp_record |=` → `=` mutant is equivalent.**
  - `job_parse_options_for` sets `pp_record` only when the relaxation is active, and that needs a namespace rule, so `rules` is non-empty there.
  - `Loaded::parse_options()` has `pp_record` false.
  - So I mutated the three sites to "off" instead (M5_pp_*).

## Re-check d's items

| Item | Status | Evidence |
|---|---|---|
| WA-D1 / MF-D1 | Closed, as a class | Q1 |
| WA-D2 / SF-D1 | Closed | w01 and w01b fixtures; F4_sfd1_off killed by 2 `rules` fixtures |
| SF-D2 | Closed | `assert!` in every build (`walk.rs:999`); F4_sfd2_off killed by the should_panic test `late_tests::wp180_fr4_a_first_match_after_the_decision_fails_closed` (my summary script missed the "should panic" form; the log confirms the kill) |
| SF-D3 | Closed | `NO_RECORD`; killed by `wp172_map_unit_owned_non_input_buffer_without_decl_succeeds` |
| SF-D4 | Closed | e09 pinned as w02, M_stolen killed by it; M_mapkey_note survives, kept with a comment, accepted; M_ns_dep_note obsolete |
| SF-D5 | Closed | Killed only by the kiln unit test `fr4_tests::the_unknown_slot_is_unordered...`; no fixture, acceptable |
| N-D1 | Resolved | c3u is now killed by w01 and w01b |
| N-D2 | Unchanged | c7 alone survives (equivalent) |
| N-D3 | Informational | No change |
| N-D4 | Closed | Late state is per walk; F4_nd4_shared killed |
| N-D5 | Same here | No status 137, no capped-run kills |
| N-D6 | Did not recur | No flake in `slip_digest --lib` this time |
| M2 | Closed | At the digest level, and end to end through `slip declare` with the real names (my probe; pin it, SF-E3) |

## Q1: MF-D1, closed as a class?

**Yes.**

- **x1, x1b, x1c and re-check d's WA-D1 probes:** not verified in both orders, each with a pending entry at `dep/dep.h:1:1`.
- **Through `slip rename` (e1):** `state not_verified`, the pending line, `--write` refused, nothing written.
- **Witness outside `--only`:** the run is "verified of the selection", which is the named "Only analysed observers" rule, and `--write` needs `--allow-partial`.
- **Witness `failed`, or its shard not accepted:** the run is `Incomplete`. Section 44 is folded only from accepted shards (`run.rs`, `read_sections`).
- **Witness unverifiable:** it still carries the section (SF-E1).
- **Two witnesses, one resolved:** u2 pending plus u3 `Mismatch [Indeterminate <order>]` gives `NotVerified` in both orders.
- **Observer with no job:** under rules every `ok` observer gets a job (`check.rs` `gets_job`); one that does not parse is counted, and the state is `Incomplete`.
- **Reuse from the cache:** there is no verify-shard reuse. The only "cache" is the blob publish cache, and `add_unchanged_at` refuses under rules.
- **Older Slip:**
  - A store written by an older Slip has no section 44, and its result was concluded by that Slip. `slip apply` uses the recorded state, which is general versioning and not this class.
  - An older reader refuses section 44, because it is critical.
- **Consumers:** each reads `Report::verdict()` / `to_json`, or reads the result's `state` that `conclude` derived from it:
  - `slip verify`, `slip check`, the transform's conclusion and `slip apply`'s permits;
  - the script API (`script_test.rs` reads the report JSON "verdict");
  - xtask `demo.rs`, `invariants.rs`, `corpus/rename.rs:772` (`r.result.state`) and `transform/run.rs:900`.
  - `slip declare` reads owned lists, which mark the lists incomplete (M2).
  - `slip dump` only renders the section.
  - I found no consumer that reads shard verdicts directly.
- **"No other dropped causes":** true.
  - `pending` holds only `SKIPPED_GROUP_IN_TAINTED` (`owned.rs:1311`) and `READS_OWNED_MACRO` (`:1402`).
  - The inclusion taints (NO_INCLUSIONS, INCOMPLETE, UNMATCHED) go straight to the taints and are never deferred.
  - The `counted` filter is always true under rules.
  - The tainted cause is carried too (`zz_e_tainted2`, SF-E2).

## Q2: limit (iii), `-D`

**What happens:**
- It is the same wrong answer as WA-D1, by a different mechanism: the cause is never raised, rather than raised and dropped.
- An owned `-include own/cfg.h` is pending, and the run is not verified.
- Mixed (u2 by `-D`, u3 by an owned `#define`): u3 is pending, so the run is not verified. The hole needs every witness to be on the command line.

**Reachable in the migration:** yes. Each compilation database entry carries `-D` per translation unit, and a read-only dependency header can guard an inclusion of owned code, or an owned-type signature, on a macro that the owned build sets with `-D` and the dependency's own build does not. The `slip rename` reproduction above is exactly that.

**Recommendation:** keep it a named limit for this merge (it predates FR4 and is pinned), but put it before the operator ahead of the migration's first `--write`, with a follow-up package. Fix options:

- **(a) Declare the shared macros.** A declared list of dependency-shared macro names in DECL, plus parsing each observer's argv `-D`/`-U` and treating those names as owned. One format field and argv parsing: about one package.
- **(b) Narrow with Kiln.** Kiln WP-3728's recording of directives in skipped groups would narrow refusal to groups holding an `#include` or an owned name.
- **(c) Minimum.** A run-level count and note of skipped read-only groups whose condition read a command-line macro. Small: about half a package.

Treating every command-line or predefined name as owned is not viable. The R_sfc1 mutant (built-in definitions owned) turns 28 fixtures red, and the predefines (`_GNU_SOURCE`, `NDEBUG`, `__STDC_*_MACROS`) would refuse nearly every LLVM translation unit.

## Q3: the merge

- **`pp_record` on every post and overlay path:** yes.
  - `post_walk` `verify_job.rs:426`;
  - `overlay_walk` `:582`;
  - `post_again` tree, `parse_pp(..., !rules.is_empty(), ..)` at `:702`;
  - `overlay_again` `:729`.
  - Each "off" mutant is killed by dozens of tests outside my probes.
- **G-str options:** unchanged (written, lookups, relax). The diff against main adds only the `pp_record` lines and the section 44 plumbing.
- **Step 4:** unchanged. It records only when the relaxation is on, which is main's design.
- **Both overlay cases:**
  - with a relaxed string site: markable 1, `a` `Verified`, relaxed 1;
  - with none: markable 0, `a` `Mismatch`;
  - in both, u2 carries section 44 and the run is `NotVerified`.

## Q4: SF-D1 to SF-D5 and M2

See the status table above. M2 holds end to end under the real names. The CLI test outside my probes still uses made-up names (SF-E3).

## Q5: mutation table

`switch4.py`'s 46 entries plus my 6, under a runtime `ZZ_MUT` switch, all reverted with `git checkout -- <file>`. Base runs were clean, apart from my one mis-shaped probe, which was then turned into a print-only probe.

| Mutant | Killed by (outside `zz` probes) |
|---|---|
| D_nodefer | `inert` a_rule_that_matches_nothing, fr3 late_tests (2), fr3 shared header, every fr4 x1/variant test |
| D_nodepnote | 6 fixtures, s17 stage 3, wp146_joins |
| D_nofallback / D_nolate | `wp180_fr3_a_late_match_still_refuses` |
| D_opener | 16 tests (late_tests, fr2, sweep axes 1–6, w1 opener) |
| F4_m2_off | `owned_lists::wp180_fr4_inclusion_state_and_pending_causes...` |
| F4_nd4_shared | `wp180_fr4_a_nested_walk_keeps_its_own_late_state`, fr3 late |
| F4_pending_unread / F4_pending_unset | 6 / 9 fr3 and fr4 observer tests |
| F4_sfd1_off | 2 `rules` fixtures (w01, w01b) |
| F4_sfd2_off | should_panic `late_tests::wp180_fr4_a_first_match_after_the_decision_fails_closed` |
| F4_sfd3_empty | `wp172_map_unit_owned_non_input_buffer_without_decl_succeeds` |
| F4_sfd5_off | kiln `fr4_tests::the_unknown_slot_is_unordered...` |
| F_compound, F_earlier, F_undef, F_wa1drop | 1, 3, 11 and 49 fixtures, plus tests |
| F_mf2seed, F_tainted_import | probe_d and axis 6; axis 6 tainted import site |
| M_infl_def, M_push_nonro, M_stolen, M_taint_read, M_unmapped_note | 12, 3, 1 (w02), 4 and 56 fixtures |
| M_pp | `wp172_map_task_files_errors_and_cache`, `wp172_parse_owned_inert_and_section_43` |
| R_sfc1, R_sfc3 | 28 fixtures plus the command-line tests; H2 test |
| R_wac1, R_wac1_ctx, R_wac1_elif, R_wac1_inc | 17, 1, 1 and 4 fixtures |
| R_wac2_owndef, R_wac2_pop, R_wac2_roundef | 4, 4 and 1 fixtures |
| c1, c2, c3u, c4, c5 | 1, 1, 2, 46 and 3 fixtures |
| c6, c8, n1, n7, n8 | u2 test; axis 2; sf1_e3; 1 fixture plus axis 2; 3 fixtures plus 8 tests |
| c7 | **Survives** (accepted, named) |
| M_mapkey_note | **Survives** (kept with a comment, accepted) |
| M5_unfolded (`Report` does not fold section 44) | x1, x1b, x1c, every fr4 variant |
| M5_only_det (section only when the verdict is determinate) | **Only `zz_e_witness_unverifiable_still_carries`**: SF-E1 |
| M5_pp_post / M5_pp_overlay / M5_pp_again (record off) | dozens of tests in `rebuilt`, `stages`, `verify`, `gstr`, `rename` |
| M5_tainted_only (tainted cause not carried) | **Only `zz_e_tainted2_w1_dropped_and_carried`**: SF-E2 |

The brief's "pending set cleared on a cache hit" mutant has nowhere to go, because there is no verify-shard cache.

## Q6: regressions

All green on the clean head:

| Crate | Target | Result |
|---|---|---|
| `slip_digest` | `--test rules` | 46 passed |
| `slip_digest` | `--test inert` | 8 passed |
| `slip_digest` | `--test owned_lists` | 10 passed |
| `slip_digest` | `--lib` | 374 passed, 4 ignored; no counterfactual flake |
| `slip_cli` | `--test verify` | 49 passed |
| `slip_cli` | `--test gstr` | 23 passed |
| `slip_cli` | `--test rebuilt` | 26 passed, 1 ignored |
| `slip_cli` | `--test ownership_observers` | 53 passed |
| `slip_cli` | `--test pitfalls` | 21 passed |
| `slip_verify` | `--lib` | 1 passed |

## Over-refusal count

- **New in FR4:** 2, both accepted and named in §9.2 (f): d04 and d04c.
- **Carried over:** 9 named (t01, t02, q14, q15, p01, p01b, p03, p06, p11), plus r03 (conservative).
- **Plus a class:** N-E1, the run refused for a translation unit no rule matches; not measurable here.
- None of my probes over-refused.

## Kiln findings

None.

## Housekeeping

- Probes are copied to `/Volumes/AgentWork/slip-helper/.build/review-180/e/probes/` and the originals deleted:
  - `zz_obs180e.rs`
  - `zz_rename180e.rs`
  - `zz_gstr180e.rs`
  - `zz_enum180e.rs`
- C++ probes are in `/Volumes/AgentWork/slip-helper/.build/review-180/e/cxx/`.
- Mutation switch, driver and logs are in `/Volumes/AgentWork/slip-helper/.build/review-180/e/mut/`; the summary is `/Volumes/AgentWork/slip-helper/.build/review-180/e/mut/summ.txt`.
- `/build/slip-helper/zz-180e` is removed, the switch is reverted, and `git status --short` is empty at `abb1dc8ea`.