# WP-172 Stage 2 review: PR #49, head `2d0ef354`

## Verdict
**Merge as trusted base.** I found no path on which `slip verify` says `Verified` for a pair it should not. I tried every shape in Q1 end to end, plus stale, partial and other-run lists, missing data, and the walk's inertness.

There are two things to resolve, neither of which blocks this merge:
- **Item 9:** 26 of the 33 `differs` fixtures give reasons outside the item's allowed set, and the test accepts them.
- **WP-180:** a hazard that appears only when WP-180 FR3/FR4 lands together with this work.

## Wrong answers
None found.

## Must-fix
**M1. Item 9 accepts `differs` reasons the item does not allow** (`crates/slip_digest/tests/rules.rs:2938`).
- The test checks the list of differing entries but throws away the reason (`_reason`).
- Only 7 fixtures use allowed reasons: `unlisted`, `moved-listed-by-mistake`, `local-entry-wrong-file`, `file-entry-does-not-cover-external`, `key-entry-does-not-cover-local`, and `whole-namespace-receives-moved` with its `dep-opened` variant. `whole-namespace-dep-opened-dep-only` arguably fits "names a namespace no owned code opens".
- The other 26 carry new free-text reasons. Neon reported them in `spec/landed/exec/WP-172.md` §8.4, but writing them into `enumerate.txt` blesses them, which item 9 forbids.
- I re-ran all 33 with the generated list in place of `existing.txt`. None gives a wrong `Verified`.
  - The deliberately wrong guard fixtures become equal, which is correct.
  - The probe-abort and r2 fixtures give fewer findings, but still findings.
- What is needed:
  - The coordinator rules on each class: fixture artifacts (dummy `other::y()` entries, `post` mocks of another observer, deliberately wrong lists, a class-only table, the F2 probe) or package findings.
  - The test checks the reason against the allowed set plus whatever the coordinator rules in.
  - The chained-rule class (6 fixtures: `chained-existing-left`, `chained-existing-left-kept`, `rebuilt-existing-left`, `probe-abort-holds0-clean-r2`, `probe-abort-holds0-r2`, `probe-abort-enclosing-holds0-r2`) is a package finding; see S2.

**M2. Integration hazard with WP-180 FR3/FR4 (not reachable on this head).**
- I checked WP-180 on `wp/180-fr3` at `9cefb68a`.
- `init_inclusions` pushes `owned/no-inclusions`, `INCOMPLETE_INCLUSIONS` or `UNMATCHED_SKIPPED` onto `w.taints` the first time it is called, and that call happens during the main walk.
  - That is before `taints_before` in `crates/slip_digest/src/owned_lists.rs:97`, so the drain at :114 never sees those taints.
  - In the `Unmatched` state every file answers read-only, so the lists come out empty with no cause.
  - The shard is `ok` with an empty section 43, and `slip declare` silently writes a shorter list. The brief counts that as a wrong-answer class.
  - It would still fail closed at verify, through the key bijection and the observer's own taint.
- Skipped-group causes wait in `owned_state.pending` and go onto `taints` only once a rule matches. Under the empty table they never do.
- Stage 2's unit test injects cause names that are not WP-180's real ones (`owned/missing-inclusions`, `owned/skipped-group`).
- Fix: whichever of WP-172 and WP-180 merges second must make an `Unmatched` state, and any pending cause, mark the lists incomplete. Its test must use the real causes.
- On this head, no ownership code pushes those taints (`init_inclusions` and `SkippedInclusions` do not exist yet).

## Should-fix
**S1. `unlisted` and hand `existing` lines that are silently ignored.** No wrong `Verified`: the `DECL` as written is sound. But a line the person wrote does nothing, and nothing says so.
- **F3:** `existing acme::newlib` plus `unlisted acme::newlib::q()`.
- **F4:** `existing acme::newlib` plus `unlisted acme::newlib::inner`. A hand-written whole entry is decided before `unlisted`, and nested spaces then become `covered`.
  - The order is in `crates/slip_reduce/src/existing.rs:485-499`.
  - `descendant_amended` only stops a *generated* whole.
  - Item 7's table puts `unlisted` before `covered`, so the code differs from it here. The whole entry would cover the space at verify anyway.
- **F5:** `unlisted acme::newlib::C::m()`, a class member.
  - `resolve_unlisted` adds the direct parent, the class `C`, to `members` (`crates/slip_cli/src/declare.rs:1008-1013`), which has no effect.
  - `acme::newlib` stays whole, and no review line appears.
- Trees (rule `relocate legacy => :: acme` plus `enumerate`):
  - a.cpp: pre `namespace acme { namespace newlib { int q(); } }` plus `legacy::g()`; post `acme::g()`.
  - b.cpp: adds `acme::newlib::inner::z()`.
  - All three report `verified`, and the review shows only `whole acme::newlib`.
- Fix: refuse such a line, or report it.

**S2. Chained rules: the enumeration lists entries of a space whose own key a rule produces.** This over-refuses and fails closed. It is rare in LLVM: it needs a namespace that is both a target and a source.
- Tree (case H1; both images compile with `clang++-19 -std=c++20`):
  - `relocate legacy => :: acme`, `relocate acme => :: modern`, `enumerate`.
  - pre: `namespace legacy { int z(){return 1;} int g(){return z();} } namespace acme { int z(){return 2;} int y(){return z();} }`
  - post: `acme::{z,g}` and `modern::{z,y}`.
- Result:
  - The generated list holds `acme::z()` and `acme::y()`.
  - verify finds `changed legacy::g()`, `removed legacy::z()` and `indeterminate acme::z()`, and says `not verified`.
  - With no list (H1n) it says `verified`.
- Cause: the produced-key exclusion (`existing.rs:401-407`, used in `select`) covers entity keys only. Space `acme` is the pre key that rule 2 produces, yet it is still decided as `members`.
- Fix: treat a space whose key is produced, and everything under it, as not listed. The 6 chained `differs` fixtures in M1 are this class; neon's workaround is to add `unlisted acme::z()` by hand.
- Related shape (I1–I3): flattening a namespace into its parent, `relocate llvm::cl => :: llvm`.
  - The generated list puts `llvm::cl` whole; the source namespace's own key is produced.
  - The correct flatten verifies (I1).
  - Forgetting the move entirely (I2), or forgetting part of it (I3), is caught by the stale-rule check (`stale 1`, `not verified`).
  - No wrong answer, but listing the source whole is surprising in the review.

**S3. Test gap: `unlisted` climbing two or more levels down.**
- Mutant R-M2 (`unlisted` climbs one level only) survives every non-`zz` test.
- My probe `zz_unlisted_two_levels_down` (`unlisted acme::sub` must keep `acme::sub::a::b::f()` out) passes on the head and fails under the mutant.
- Add a test with three or more levels to `crates/slip_reduce/tests/existing.rs`.

## Notes
- **Section number.** `docs/wp/WP-172.md` lines 23, 57, 130, 166, 308, 417, 577, 701 and 727 still say "section 35". The code (`formats/owned_lists.rs:42`, ID 43), `spec/model.md` §8.12 (lines 595, 626, 1507), `spec/exec.md` and the handback (line 747) all say **43**, which is right: WP-150 took 35 for `ownership`. The specs agree with each other; only the item text is stale.
- **Doc comment.** `owned_lists.rs:76-79` says `w.unit.cause` is restored; no code touches it. Restoring is moot anyway: the only caller with `owned_lists: true` is `map_unit_owned`, through `lib.rs:542` with `|_,_,o| o`, so the `Walk` is never read after the lists are formed.
- **Staleness.** `check_existing_staleness` (`verify_cmd.rs:75-105`) compares only `map_run`, not `files`. That is safe because the `DECL` itself carries `files`, so a different ownership means a different `DECL` id.
- **Write order** (`declare.rs:1666-1680`): the `--existing-list` file, then the record, then the `DECL`. A failed `DECL` write leaves the record without a `DECL`; that is harmless, since it is keyed by the `DECL`'s id.
- **Members-only:** it fails closed on `c-linkage-in-listed-namespace` (limit 5) and `whole-namespace-empty`. Neon excluded both.
- **WP-144 view-unit over-refusals** (B1, B2m, B3, D4, E3): these come from WP-144, not Stage 2; a hand-written list gives the same result.
  - B1/B3 is moving code into an existing nested namespace that has no legacy twin. It gives "added legacy::newlib (the moved part of acme::newlib)".
  - B2 is a namespace that exists only in the post-image, which W4 cannot see, as designed.
- **A missing map shard is counted as skipped.** `declare` then succeeds with a list from the other observers; its W3 view may make a namespace whole. verify of that observer then says "unverifiable: no map shard", so the result is incomplete, never `Verified`. A later re-parse makes the record stale.

## Q1: a moved entity counted as existing
Every case ran end to end (`parse --owned`, then `declare --existing-list`, then `verify`).

All correct:
- **A:** W3 sees an observer outside `--only`; `members`; verified.
- **A2:** an observer skipped as `diagnosed`; `acme::detail` whole; the verdict is incomplete.
- **A3:** verify with `--only b.cpp`; verified.
- **B4:** an inline nested namespace whole; verified.
- **D1, D3:** a produced key excluded on every path (`wide`, `local`, `whole`); verified.
- **D2:** a hand `existing` line for a renamed entity; the entry is unused; verified.
- **E1, E2:** a `static` in a header, and an unnamed namespace in a header, each included by two TUs; verified.
- **F1, F1o:** an `unlisted` namespace climbs to a nested space that a second list opens; the expected mismatches.
- **F2:** correct.
- **G1:** the normal form drops a hand entry under a generated whole.
- **G2:** a hand whole entry blocked by W3 gives a finding (fails closed).
- **G3:** a whole namespace holding a dependency entity; verified.

A moved entity arriving in a generated whole `acme::newlib`:
- **Correct migrations, all verified:** U1 (using-declaration), U2 (an explicit specialisation for a moved type), U3 (a friend of a moved function), U4 (an owned out-of-line definition of a dependency's `legacy::newlib::f`).
- **Wrong variants, all `not verified`:** U1b, U2b and U3b (the specialisation, using-declaration or friend dropped or replaced). The whole entry hides nothing.
- **W4** (a rule parent two levels down, or into an inline or unnamed namespace) is covered by the unit tests and by mutant R-M8.
- Over-refusals: S2, plus the WP-144 notes.

## Q2: missing data never gives a shorter list
- I checked these by hand: a corrupt shard (trailer), a truncated shard, shards from a second map run with a different `--owned`, a missing blob, and an absent section 43. Each gives status 3, and none of the `DECL`, the list file or the record is written.
- A second map run with the same ownership mixes shards of identical content, and the record names the latest run.
- Round check: `enumerate.rs:173`.
- Shard reads come first. Every error in either blob pass, and every merge or decide error, returns before any write.
- Shards with `map.owned.unkeyed > 0` and no cause are refused (`enumerate.rs:195-220`).
- `publish_owned_lists` (`worker.rs:147`) is the only publish path, and the map path and the script-transform map path both go through it. `enumerate.rs` is the only reader.
- The worker's cache is keyed by content id, so it cannot serve stale content.
- Exception: M2, at integration.

## Q3: staleness
- After a re-parse, verify of the old `DECL` stops with status 3 before any job starts, with the exact spec message. It writes no run record or job.
- A `DECL` with no record (written by hand, or with its record removed) runs as written. With a stale list it fails closed: case T gave `removed legacy::x()` and `added acme`.
- Re-declaring replaces the record atomically.
- Eight concurrent declares (two plans, sharing one store): all exited 0, gave identical `DECL`s per plan and one record per `DECL` id, and left `tmp/` empty.
- A record whose `files` id differs is not checked; see Notes.

## Q4: the walk is untouched
- I parsed 14 LLVM `lib/Support` TUs with and without `--owned src/llvm` (debug build), and 5 more with `--owned lib/Support`.
- Removing section 43 and the `map.owned.*` counters leaves the shard dumps identical on every section. Lists reached 67 per observer and 1,275 wide entries.
- The fixtures (item 9) show the same.
- Restoring `Walk` state is structurally moot (see Notes). Taints raised during list formation are drained (unit test; mutants S2-M16, R-M4, R-M5). Taints raised before formation: see M2.

## Q5: a function of the set of lists
- On the 14-TU sample (`relocate llvm::cl => :: llvm`; 110 lists; 11 whole, 887 keys, 23 local), `-j 1` and `-j 8` give byte-identical `DECL` and review files.
- A reversed compilation database gives the identical `DECL`.
- My probe `zz_q5` made 1,872 comparisons, all equal: 39 seeds × 2 tables × 4 amendment sets × 6 variants. Each variant re-splits each file over 1–3 blobs, shuffles the order, duplicates a blob, and splits the passes over 1–4 parts.
- `Peak` is counted as the item says: `lists` is distinct ids, `spaces` is |T|, and `entries` is existing plus existing_local after the union with hand lines.
- The errors fire on the union: parent closure and cycles in `decide`, two keys for one id in `add` and `merge`. The scheme is checked per list.

## Q6: item 9
- The 33 `differs`: see M1.
- I re-ran three fixtures marked `same` through the CLI, hand list against generated list: `every-member-listed`, `header-static-two-observers`, and `shared-detail-deprecated-opening`.
  - Hand and generated results agree, and both match `expect.txt`.
  - The first two verified.
  - The third has exactly `changed acme::detail` and `changed legacy::detail`.
- I also re-ran all 119 fixtures with the generated list: every `same` fixture keeps its `expect.txt` in default mode.

## Q7: mutation table
Every mutant was reverted with `git checkout -- <file>`.

| Mutant | Killed by (non-`zz`) |
|---|---|
| S2-M1 `moved` from the unmapped parent | `slip_reduce --test existing` (5 tests) |
| S2-M2 covered by a direct `whole` only | `existing::…deep_chain_climbing_and_sorted_outputs` |
| S2-M3 W2 dropped | `…deep_chain…`, `…v_gt_1_union_and_order_independence` |
| S2-M4 W3 dropped | `…states_and_w1_to_w6` |
| S2-M5 W4 dropped | `…w4_and_produced_key_exclusion` |
| S2-M6 covered entries kept | `…given_normal_form`, `…deep_chain…`, `…states…` |
| S2-M7 produced key listed | `…w4_and_produced_key_exclusion` |
| S2-M8 union `opened` from the first blob | `…v_gt_1_union…` |
| S2-M9 `unlisted` not climbed | `…unlisted_climbing_and_review` |
| S2-M10 no section 43 read as empty | `enumerate::wp172_item10_every_input_error_writes_nothing` |
| S2-M11 missing blob read as empty | same |
| S2-M12 `files` id not compared | same |
| S2-M13 plan selection instead of the full plan | `…wp144_collision_across_observers_is_not_verified`, `…amendments_unlisted_and_skipped_shards` |
| S2-M14 staleness record not compared | `…staleness_guard` |
| S2-M15a review not sorted | `…deep_chain…` |
| S2-M15b `existing` not sorted | 6 `existing` tests |
| S2-M16 taint drain dropped | `owned_lists::tests::captures_post_output_taints_and_aborts_into_owned_causes` |
| S2-M17 incomplete check dropped | `…incomplete_owned_lists_fail_closed` |
| S2-M18 partial blobs published | `worker::tests::wp172_failed_publish_owned_lists_does_not_cache` |
| R-M1 hand key under a whole entry kept | `…given_normal_form` |
| **R-M2 `unlisted` climbs one level only** | **SURVIVED** (S3) |
| R-M3 undecodable record ignored | `…staleness_guard` |
| R-M4 abort delta not drained | `captures_post_output_taints…` |
| R-M5 cycle delta not drained | same |
| R-M6 nested `unlisted` does not block a whole parent | `…unlisted_climbing_and_review` |
| R-M7 `unlisted` entity's parent not added to members | `…amendments_unlisted_and_skipped_shards` |
| R-M8 W4 checks `n` only, not `m(n)` | `…w4_and_produced_key_exclusion` |

The S2-M13 mutant failed to compile the first time (I used a private path); it was fixed and re-run.

## Q8: regressions
All green, run one at a time:

| Suite | Result |
|---|---|
| `slip_reduce --lib` | 6 passed |
| `slip_reduce --test existing` | 7 passed |
| `slip_digest --lib` | 368 passed, 4 ignored |
| `slip_digest --test rules` | 23 passed |
| `slip_cli --test enumerate` | 9 passed |
| `slip_cli --lib` | 32 passed |
| `slip_model --test formats` | 48 passed |

The flaky `counterfactual_oracle_*` test did not fail.

## Kiln findings
None.

## Housekeeping
- The probes, drivers, logs and case archives are in `/Volumes/AgentWork/slip-helper/.build/review-172/s2/`:
  - `zz_rules172.rs`, `zz_q5.rs`
  - `zz_run.sh`, `zz_q4.sh`, `zz_q8.sh`, `zz_mutants.py`
  - `mut/`, `q8/`, `zz_item9.log`
  - `zz_cases.tgz`, `zz_cases_u.tgz`
- The originals are deleted, `/build/slip-helper/zz-172s2` is removed, and `git status --short` in the worktree is empty.