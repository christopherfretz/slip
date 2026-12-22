# Migration work in progress

Only the handover refs are snapshots. No review branch changed during handover. The base used here is main at `1e23e3be78250a18d6b173961c268330f144ccd2`. Check the current landing base before making the final merges. Do not submit individual layers.

## Stack F · #374 then #373

| Layer | Snapshot | First parent | Second parent |
| --- | --- | --- | --- |
| F1 · WP-513 | `handover/f1` · `2943e53e4d86d0dafc3246c5ad8cbadcfba58030` | `5802b483ee159e95fd50ae312f9af6a85aa0967e` | `1e23e3be78250a18d6b173961c268330f144ccd2` |
| F2 · WP-510 | `handover/f2` · `6a1e4c91b3a3a3f11ef270fe435a32e1ea4b1e41` | `f69a7ae42f352f6606176606c974c6a0c55d7d2e` | F1 snapshot |

**First action.** Check out F2 recursively. Run the following before adapting any more assertions. The new Choice comparison and two audit tests are unbuilt. The 19 failing tests below are the last measured run, **before** this change. No current failure count is known for the snapshot.

```sh
cargo test --no-fail-fast -p slip_cli --lib --test migrate_run -- wp510_useless_pin wp510_generated_judgments_obey_controller_bound wp510_a_repeated_binding wp510_a_direct_vote wp476_replan_ wp476_judged_ownership wp476_shared_replan_cannot wp530_forwarder_moves wp530_each_pass --test-threads=2
```

The original full run passed 581 of 600 migration tests. A pin of f at shared.h 12..23 removed the missing-namespace diagnostic but exposed an overload failure at the same range. The site-only test reverted it despite two helped readers and zero harmed. The next judgment restored the earlier image, the terminal check repeated it, and withdrawal lost the remaining movers. A follow at 362 had also triggered a pin in F1 which WP-510 correctly does not take as a direct vote.

**Accepted change in the snapshot.** Under `crates/slip_cli/src/migrate_run`, `blame.rs` stores the complete optional `ledger::Choice` on `Signals`. In `sweep/ledger.rs`, `Projection::observe_judgment` captures it before consuming the learned vector. In `sweep/evidence.rs`, `Audit::measure` saves those signals by round and origin. Proposal reads the evidence round. `Audit::decide` checks the current direct vote against that saved choice. A site, write, context and unit must all agree. No diagnostic-text comparison, new hash or wire field. The cumulative ledger can overwrite the round for an equal choice, so looking it up there later loses evidence.

**Five conditions still to verify**

1. Keep the original expectations of `wp476_replan_at_nine_credits_only_the_written_h` (h published at nine with three pins) and `wp530_forwarder_moves_with_its_caller_and_retains_its_declared_keys` (three movers). Neither fixture existed at the reviewed #373 head.
2. `wp510_useless_pin_releases_its_closure_and_reports_the_unrepaired_origin` must still revert unchanged. Retain all reviewed mutation coverage, including the clear-origin check.
3. Add an end-to-end changing-context control alongside the new audit tests. In the WP-476 SHARED fixture, include a read-only declaration `namespace legacy { template<class T> int f(T**); }` before the owned f(T*) for both readers. Compare #373 and the join on this same program. Record whether a useless pin stays, whether the next repair runs, and the published state. An unnecessary stay is a completeness limit. The new audit test alone does not discharge this requirement.
4. Keep `wp510_generated_judgments_obey_controller_bound` green. Check the one-decision guard per origin and repair kind. A changing context must not reset it. The pass budget and terminal comparison still bound judgments.
5. Mutate back to site-only comparison and require both lost-publication tests to fail. Disable reversion and require the useless-pin control to fail. Show these kills in the final merge message.

### Stack F conflict decisions already applied

Paths below start at `crates/slip_cli`. Each numbered hunk follows file order.

- F1 only, `src/worker.rs`, `map_shard_migrate_plan`. Keep main's early discovery return. Take #374's pasted-argument capture on the regular `physical && judge_sites` path. Preserve the written-declaration extraction and append recorded paste bytes to judge offers only. The early return discharges the old discovery guard.
- F2, `src/args.rs`. Keep F1's optional residue budget and #373's `ladder_options` parser for ledger, pass count and judge limit.
- `src/migrate_run/repairs.rs`. Keep #373's `active_writes` for replay and F1's `test_forwarder` and `sources` to retain created-key provenance.
- `src/migrate_run/sweep.rs` hunk 1. Combine the #373 decision log, cursor, terminal round, saved baseline and replacement with the lower actual-judgment counter. Carry that counter once across replans and finish.
- Hunk 2, `Progress::observe`. Retain the two lower length observations and `retry_stopped` for one credit per newly incomplete reader. Use #373's quality-aware keys so a follow becoming a direct vote counts at the same rung.
- Hunk 3, report. Keep #373's active evidence and comparison labels. Keep F1's `unchanged_declarations`, `release_selected`, `base_only`, body delivery check and held-map argument. This retains the independent published census.
- Hunk 4, retry. Take #373's withdrawn-only step accounting and provisional retry even when no new pin appears. Preserve F1's withdrawal bound.
- `tests/migrate_run.rs`. Register both `wp510_cascade` and `wp513`.
- `tests/migrate_run/wp466_wraps.rs`. The original specialization has a free wrap cut at the join. Check the two keys and primary-specialization edge, the covered follow, exact cut, second judgment, compiler result and both moves. The new `wp466_specialisation_shares_the_primary_hard_pin` macro-prefix twin removes that cut and retains the pin/replan assertions. Both must publish two movers. Kill the one-key family mutant.
- `tests/migrate_run/wp476_passes.rs` hunk 1. Preserve the lower helper and replay coverage. At budget 1 the terminal S pin banks the independent mover, then no advance. Check 5 + 4 + 1 sweeps. The same input at budget 2 reaches replay, two rechecks per pass, 6 + 6 + 3 sweeps, one step back and three dropped origins. The two tests are `wp476_terminal_pin_stops_the_second_pass_after_withdrawal_rechecks` and `wp476_final_gate_replays_after_withdrawal_rechecks`. Both publish only other. Kill the mutant bypassing replay.
- Hunk 2. Keep #373's seven sites at budget 1 because the terminal comparison precedes any forwarder. Use three actual offered readings, W = 1 + 7 + 3 + 3, bound 35. Multiplying sites by two readers gave 57. The lower run with an eighth site and three readings gave 37. Preserve the exact bank and both withdrawal rechecks.
- `tests/migrate_run/wp489_stepback.rs`. Keep F1's first-image helper, pasted and plain variants. DISCARD_PASTE exercises the discarded paste that #373 spelled DROP. Add a separate DROP case only if a measured difference requires it.
- The WP-513 file-paste case now confirms the same unobserved image at J5 after J4, still verify_rejected. Body-paste repeats J1's uncharged diagnostic at J2 and confirms the two-write withdrawal at J3, still base_verified. Keep empty patches and terminal identities. Four callers in physical_tests/wraps.rs and rollback.rs now pass true for ordinary pin eligibility.

### F2 production joins and pending checks

- `sweep.rs:1013,1020`, `unheld_movers` excludes local pins and holds. `live_after_undo` additionally excludes withdrawn entities. `sweep/transition.rs` uses the former for skip_known. `sweep/cursor.rs:277` retries with the latter after undo. Remove the held-key exclusion and run `wp510_step_does_not_retire_a_held_choice_using_a_moving_vote` and `wp510_undone_trial_retries_only_in_the_restored_hold_context`. A vote in the moving context must not retire an unjudged spelling in the held context.
- `sweep/baseline.rs:47,280` saves and restores the held map including original site, pin and cause. It replaces the obsolete shared-write set. A rejected candidate's hold must not survive restoring the baseline.
- `blame.rs:515`, `sweep/ledger.rs:306,344`, `sweep/evidence.rs:198,304,330` are the new identity changes. `sweep/evidence/tests.rs` adds the two audit controls. At `sweep/evidence/tests.rs:94`, `wp510_a_repeated_binding_after_a_context_change_remains_rejected` expects the pin to stay accepted while the reader is still rejected and that pin is exhausted. At line 140, `wp510_a_direct_vote_must_match_the_evidence_round_choice` exercises changed write, unit and one-sided absence. Both synthetic absent choices still compare equal. Production uses the observed choice. Check a missing choice on only one side, storing the wrong evidence round and deleting the observed choice.
- Persistent complaint recipe for the required comparison. Each of two C++20 mains includes the read-only f(T**) header, defines `namespace legacy { template<class T> int f(T*){return 0;} }` and `namespace legacy { inline int* h(){return nullptr;} }`, then includes shared.h from inside namespace sub after declaring namespace acme there. Only the second reader declares `int h();` inside sub::acme. shared.h defines `#define FUN ::legacy::f` then `static int use(){return FUN(legacy::h());}`. Run with `--from legacy --to acme --site-ladders --judge-rounds 5`, empty policy, one job. Before the Choice edit the same complaint persisted at 12 across two base choices with different contexts. Reversion then another hard pin left one mover at J4. The actual #373 and post-edit comparisons are outstanding.

The bound relies on two different identities. `sweep/evidence.rs:304–375` compares Choice to decide whether the original vote remains, then marks **(origin, kind)** decided irrespective of context. `restore_decisions:424` advances past decided co-location, hard-pin and macro-body attempts. A new participant context does not clear that set. `next_batch:378` consumes split halves and deferrals, marks deferred retries and skips already covered families. Changing the decision key to include context would invalidate the argument. The property test and the real persistent-complaint comparison remain outstanding.

### Last complete F2 failure inventory

Run `cargo test -p slip_cli --test migrate_run` afresh. This table is from identical inputs on F1 and F2 **before** the Choice edit. Only the first two rows lost movers. Confirm the other changes under the new join before asking to adapt any assertion. Preserve a control for each superseded behavior. A different stop state or a loss of movers must be reported before edits.

| Test or group | F1 to previous F2 and reason |
| --- | --- |
| `wp476_replan_at_nine_credits_only_the_written_h` | 1 mover at J9 to 0 at J6, f pin reverted after the error changed |
| `wp530_forwarder_moves_with_its_caller_and_retains_its_declared_keys` | 3 to 0 at J6, same reversion before forwarder |
| `wp476_replan_budget_loss_withdraws_h_at_five` | 7 to 6 comparisons, 2 pins to 0, still base. Same f reversion |
| `wp476_judged_ownership_abandonment_restores_the_complete_bank` | banked/abandoned to banked/no_advance, still 1 at J8. Same reversion. Preserve a real abandonment test |
| `wp465_known_loss_pasted_kv_with_reference_withdraws_two_movers`, `wp465_known_loss_pasted_kv_without_reference_withdraws_one_mover`, `wp465_shared_reset_matches_the_published_sides_and_declared_keys`, `wp465_selected_declaration_releases_the_reset_use_before_comparison` | J3 to J4, terminal repeat of J2 before base withdrawal. Rerun the remaining variants after the first failing assertion |
| `wp465_macro_member_holds_the_partial_from_its_header`, `wp489_macro_member_and_mover_in_different_readers`, `wp489_macro_nomination_reader_gets_both_directive_edits` | 1 to 4 movers, 3 to 0 pins, J2 to J3. Retry root at 36 instead of pinning follow at 98. Pre-pinned control stays 1 |
| `wp468_unit_pin_alone_counts_as_a_step_back_round`, `wp489_second_step_back_replans_at_the_judge_ceiling` | Terminal element from J2 replaces the second repair. Same 0 and 1 movers respectively |
| `wp468_unpasted_second_call_is_a_site_step` | Terminal from J1 instead of J2. Same base at J4 |
| `wp468_unpasted_wrap_is_retried_before_the_pin` | No redundant hard pin at 76. Root and unit pin at 26 retained, 2 movers at J3 |
| `wp489_replan_carries_the_settled_pin_but_retries_the_tentative_wrap`, `wp489_unpasted_replan_follows_the_first_wrap` | Reuse the recorded wrap vote at 58. J3 to J2 and J4 to J3, still 1 mover each |
| `wp500_diagnostic_without_a_split_pair_skips_the_late_opening_guard` | J4 to J7, J1 terminal baseline repeated at J6 after five choices, no guard, 1 mover |
| `wp530_each_pass_banks_a_new_forwarder_and_keeps_the_earlier_ones` | banked/banked/banked to banked/banked/no_advance. Four movers in two gains |

Watch `wp476_shared_replan_cannot_spend_a_fifth_choice_at_four` after the Choice edit. It expects the earlier rollback at the same origin. If it changes, measure the new trace before changing assertions.

### F gates and mutation inventory

F1 passed the 591-test migration suite, 284 focused tests, library and driver checks, strict Clippy, lint, formatting and preflight. Only the first four F1 mutations ran and were killed. F2 passed 29 joined cases and the selected unit tests **before** the 19 failures. Rerun the entire sequence on the final trees. Include `wp495_status`, `wp463_retirement` and `wp530_driver`. The list below is a plan except for those first four kills. Run one mutation at a time, require the named assertion failure, restore and rerun.

#### F1 mutations and expected witnesses

- `M-capture` → `wp513_paste_in_another_reader_excludes_the_new_argument_offer_in_both_orders`
- `cross-reader` → `wp513_paste_in_another_reader_excludes_the_new_argument_offer_in_both_orders`
- `body-tier` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `file-tier` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `staying` → `wp513_staying_stringized_argument_with_refused_spelling_gets_no_offer`
- `invoked` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `directive_use` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `record_gap` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `use_unrecorded` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `M5` → `wp513_identical_text_for_different_overloads_is_not_consensus`
- `M21` → `wp513_paste_on_the_last_argument_token_in_another_reader_excludes_the_offer`
- `no-record` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `missing-offer` → `wp513_different_landings_have_no_candidate_and_count_the_cause`
- `prior-offer` → `wp513_existing_file_offer_is_refuted_via_the_paste_invocation`
- `no-expansion` → `wp513_existing_file_offer_is_refuted_via_the_paste_invocation`
- `body-delivery` → `wp513_paste_with_only_a_delivered_body_write_stays_unattributed`
- `body-unit` → `wp509_expansion_roots_require_live_writes_in_the_exact_buffer`
- `containment` → `wp513_paste_with_only_a_delivered_body_write_stays_unattributed`
- `side` → `wp513_only_a_recorded_stringized_argument_can_offer`
- `mapped` → `wp513_qualified_argument_keeps_its_mapped_reroot`
- `gap` → `wp513_refused_reroot_cannot_offer_the_same_invalid_tokens`
- `direct` → `wp513_expect_eq_writes_only_the_moving_argument`

#### F2 mutations and expected witnesses

- `site-alone` → `wp476_replan_at_nine_credits_only_the_written_h, wp530_forwarder_moves_with_its_caller_and_retains_its_declared_keys`
- `never-revert` → `wp510_useless_pin_releases_its_closure_and_reports_the_unrepaired_origin`
- `missing-is-equal` → `wp510_a_direct_vote_must_match_the_evidence_round_choice`
- `wrong-round` → `wp510_a_direct_vote_must_match_the_evidence_round_choice`
- `drop-observed-choice` → `wp510_a_repeated_binding_after_a_context_change_remains_rejected`
- `single-key-family` → `wp466_specialisation_shares_the_primary_hard_pin`
- `no-replay-at-twelve` → `wp476_final_gate_replays_after_withdrawal_rechecks`
- `lose-baseline-round` → `wp513_existing_file_offer_is_refuted_via_the_paste_invocation, wp513_paste_with_only_a_delivered_body_write_stays_unattributed`
- `readers-times-sites` → `wp476_pass_one_keeps_the_ladder_withdrawal_rechecks_after_j`
- `M-held` → `wp510_undone_trial_retries_only_in_the_restored_hold_context`
- `M-pin` → `wp510_undone_trial_retries_only_in_the_restored_hold_context`
- `M-undo` → `wp510_undone_trial_retries_only_in_the_restored_hold_context`
- `M-withdrawn` → `wp510_undone_trial_retries_only_in_the_restored_hold_context`
- `M-step` → `wp510_step_does_not_retire_a_held_choice_using_a_moving_vote`
- `M-save` → `wp510_restoring_the_baseline_restores_the_shared_hold_and_its_origin`
- `M-restore` → `wp510_restoring_the_baseline_restores_the_shared_hold_and_its_origin`
- `M-stopped` → `wp465_stopped_reader_retries_once_without_a_new_choice`
- `M-quality` → `wp510_retry_at_the_same_rung_can_supply_the_first_direct_vote`
- `pending-consume` → `wp510_random_tables_consume_each_choice_once_per_context`
- `pending-skip` → `wp509_adjacent_invocations_have_separate_causes`
- `late` → `wp510_tied_baseline_uses_the_later_base_vote_before_terminal_reset`
- `tie` → `wp510_tied_baseline_uses_the_later_base_vote_before_terminal_reset`
- `follow` → `wp510_terminal_reset_needs_every_direct_vote_in_the_saved_context`
- `any` → `wp510_terminal_reset_needs_every_direct_vote_in_the_saved_context`
- `harm` → `wp510_only_the_newly_adopted_family_can_charge_a_trial`
- `site` → `wp510_only_the_newly_adopted_family_can_charge_a_trial`
- `retry-deferred` → `wp510_generated_judgments_obey_controller_bound`
- `requeue-half` → `wp510_generated_judgments_obey_controller_bound`
- `retry-base` → `wp510_generated_judgments_obey_controller_bound`
- `discard-provisional` → `wp510_atomic_terminal_uses_a_later_direct_refutation`
- `pin-on-follow` → `wp510_atomic_terminal_uses_a_later_direct_refutation`
- `require-base` → `wp510_atomic_terminal_uses_a_later_direct_refutation`
- `ignore-peer` → `wp510_atomic_terminal_matches_the_write_peers_and_context`
- `ignore-context` → `wp510_atomic_terminal_matches_the_write_peers_and_context`
- `ignore-site` → `wp510_atomic_terminal_needs_a_complete_judgment_at_the_same_site`
- `accept-incomplete` → `wp510_atomic_terminal_needs_a_complete_judgment_at_the_same_site`
- `pin-reference` → `wp510_atomic_terminal_uses_only_the_saved_declarations_and_closure`
- `pin-inactive` → `wp510_atomic_terminal_uses_only_the_saved_declarations_and_closure`
- `drop-closure` → `wp510_atomic_terminal_uses_only_the_saved_declarations_and_closure`

#### Name audit and final merge messages

The audit on the pushed snapshots found **zero lost names from the second parent** on either layer. F1 tree `047b6f701` has 2,988 distinct WP function names against 2,407 on #374 and 2,968 on main. F2 tree `b6da48a9f` has 3,021 against 2,414 on #373 and 2,988 on F1. These counts include helpers. Both first parents have the same six absent names. Their successors are already in both joins.

| Absent first-parent name | Replacement to list in each message |
| --- | --- |
| `wp288_limit_an_undeclared_change_beside_a_declared_one_is_labelled` | `wp288_an_undeclared_change_beside_a_declared_one_is_not_labelled` is called by `wp291_wp288_widened_places_cannot_hide_either_overload_change` in `tests/transform_map.rs:1430`. Rule S changed the expected label. |
| `wp500_a_withdrawal_can_reject_two_previously_clean_readers` | `wp500_known_limit_withdrawal_rejects_two_previously_clean_readers` in `tests/migrate_run/wp463_withdraw.rs:188`. |
| `wp500_ambiguous_directive_pair_is_rolled_back` | `wp500_qualified_call_avoids_an_ambiguous_import` plus `wp500_read_only_import_ambiguous_pair_is_rolled_back` at lines 500 and 571. The editable call can qualify. The read-only input still forces rollback. |
| `wp500_parseable_pair_that_changes_the_callee_is_rolled_back` | `wp500_qualified_call_preserves_the_long_overload` plus `wp500_read_only_import_changed_callee_pair_is_rolled_back` at lines 505 and 576. |
| `wp509_expansion_votes_require_live_writes_in_the_exact_buffer` | `wp509_expansion_roots_require_live_writes_in_the_exact_buffer` in `src/migrate_run/blame.rs:1159`. |
| `wp509_two_stringized_writes_get_votes_without_a_unique_root` | `wp509_first_diagnostic_is_root_at_both_stringized_writes` in `tests/migrate_run/wp509.rs:411`. The first diagnostic is the root for both writes. |

Compare each tree with both parents using `git grep -h 'fn wp' REV -- 'crates/*/tests/*' 'crates/*/src/*' | sort` and compare the resulting sets. Include test-only functions in source modules. Build one new merge per layer on the reviewed first parent. Use the actual landed main as F1 second parent and finalized F1 as F2 second parent. List each conflict, each changed expectation with old and new outcomes, and all new logic and killing tests under “supplied by neither parent”. The snapshot messages are intentionally incomplete. Only fast-forward the two approved branches after proof and send both parent pairs for stack submission.

## WP-550 · #410 · judged control and duplicate nominations

`handover/wp550` · `7acc2cc3fd78f4a2e8f1a50b02c28ec3076b8ed9` contains the complete scratch changes above `9be69cabd`. Use the tip. The first WIP commit lacked the new nomination module. No part of this fix has been pushed to #410.

**Run first**

```sh
cargo test --no-fail-fast -p slip_cli --lib --test migrate_run -- wp550_retarget_retires wp550_a_routed_use --test-threads=1
cargo test --no-fail-fast -p slip_cli --lib --test migrate_run -- wp550 protocol:: wp500_ wp517_ wp518_ wp528_ wp533_ --test-threads=2
```

The first build stopped with E0107, E0277 and E0308 because the local Result alias accepts one type. The snapshot uses `std::result::Result<Option<Site>, ()>`. That correction has not been rebuilt. There is no observed assertion failure or passing result for the new tests yet. Run strict Clippy, format, lint and the three mutations after compiling.

**Two distinct routes to the doubled directive**

- Job 56, `29051dc8a`, YAMLTraits.cpp:31. Pre-image 1013..1035 holds `using namespace llvm;` and newline. J1 retained 1029..1033 on rung 0 and inserted ` using namespace ::mason;` at 1034 After/2 on rung 1. J2 advanced the original range to rung 1, replacing llvm with ::mason while retaining the insertion. J3 and J5 repeated the double destination. The planned insertion already exists before driver proposals. Checking only driver-installed repairs misses it.
- On the same binary a routed Pair and a Step could also arrive in one generation. Reproduce with one C++20 main, empty policy, read-only dep directory, `--from legacy --to acme --judged-control --judge-rounds 20 -j 1`. Read the intermediate overlays even if the final image is clean.

```cpp
namespace legacy { struct Bits { unsigned width; }; }
using namespace legacy;
int f(Bits b) { return b.width; }
#include "dep/old.h"
int g(){return spare();}
```

The header declares `namespace legacy { int spare(); }`. A second reproduction replaces the include with `namespace legacy { int spare(){return 2;} }` and policy `stay legacy::spare`. Both require the call in g. Dropping it did not reproduce the same competition.

**Snapshot and mutation plan**

- `crates/slip_cli/src/migrate_run/sweep/control/proposals/nomination.rs:18,36,92` constructs one reversible unit for the retarget and reset to base of its exact active companion. Require a single recorded owner, matching route, range, token, slot, destination and generated pieces. Never remove an unrelated write or part of a joined unit. Ambiguity declines the step. The guard can follow the nomination.
- `nomination.rs:116`, `wp550_retarget_retires_only_the_matching_planned_second_directive`. Delete the insertion of the companion reset into unit.deltas. Separately replace `other.unit.is_some()` by false. Require this test to fail for each.
- `proposals.rs:202,226,231,239,270` collects retargets in the current batch and excludes a routed pair at the same directive. Remove `!retargets.contains(&directive)`. Require `crates/slip_cli/tests/migrate_run/wp550.rs:228`, `wp550_a_routed_use_cannot_append_the_destination_beside_a_retarget`, to fail on the actual trial image. The spec change is in `spec/landed/migrate/WP-550.md`.
- Still separate and unimplemented here is alias-plus-directive composition. Do not broadly delete every After/2 or waive verification.

**Integration before review.** The original implementation came from the #408 line. The #329 reconciliation is landed, but #410 still needs the reconciled ladder chain through #408 and the tested #355 parent after #412. Never submit the closure measurement tree. Preserve the current held projection, survey, reader identities, declared sides and physical writes when joining. Check default-mode parity on old fixtures. The earlier comparison on the old base matched 16 cases after producer provenance. Recheck the 26-import split, a harmful singleton, no moving subject, and the two changed-call controls. A regression or missing verdict cannot replace the accepted control. A rejected trial leaves image, full judgment and accepted units unchanged. A known image reuses its judgment. Empty proposals spend no judgment. No forward hard pins. The applied-group attribution gap needs WP-553 with WP-551.

## WP-551 · retreat and final dispositions

`handover/wp551` · `c435f6c1c50c1ebbef2a04887b85b812b5d9c580` is the full reporting change above `6399ab9f7`, Kiln `107764d22`. Use the tip with `disposition.rs`. Port onto the reviewed WP-550 and WP-553 join before submitting. Reconcile the shared `proposals.rs` with the duplicate-directive change, then check WP-552 pin-map replay separately. The later WP-552 binary was used to find the reporting bug. The reporting change itself was tested on the isolated WP-551 tree.

**Invariants to retain**

- A rejected reader with no site to charge must still reach reader withdrawal. The permanent control `wp551_accepted_pair_is_withdrawn_with_its_only_ambiguous_reader` in `tests/migrate_run/wp551_report.rs:199` has an editable ambiguous name, zero rungs, no generated inputs. J2 retains the pair after it trades a missing name for the ambiguity. J3 withdraws two writes and publishes the verified base. Final movers, accepted units and writes must all be zero. The adjacent two-file case at line 349 retains the independent accepted pair.
- `crates/slip_cli/src/migrate_run/protocol/report.rs:129–182` derives `units[].state` from the published image. Preserve `forward_state`, history, generations and `forward_accepted`. An accepted forward unit lost during withdrawal reads withdrawn. An accepted candidate without a published image reads unpublished. A pure withdrawal transaction receives no published credit. One missing member disqualifies the whole compound. A replaced member need not have a withdrawing reader.
- `sweep/control/disposition.rs:21–65` records reset, keep, before-file, after-file and actual reader observations. Credit only the committed reset's readers. `withdrawal_verify_round` names the successful recheck. Keep the initiating refusal separate. Match steps by position, selected base or exact content, bound token, copy source, pieces and claim keys. Match insertions by kind, anchor, text and live slots. Check all wrap halves. A base selection must have no remaining edit at the slot.
- `sweep/control/retreat_report.rs::text` uses final accepted_count and published_writes. Movement comes from the published census. `wp550_changed_call_in_instantiation` now checks historical acceptance via forward_state, final unpublished and zero credit. In xtask, `corpus/migrate.rs::execute_run`, `targets.rs::ladder_fields` and `migrate_plot.rs::HistoryPoint::judge_label` carry the last sweep's optional final count. The curve test contrasts control 41/42 with final 37/42 and 2/3 written. The ordinary path omits the field.

**Checked before handover.** 42 library, 16 migration including the compiler twin, two xtask tests, formatting, lint and strict Clippy passed. Eleven independent mutations failed their named tests. The same 60 tests passed after restoring. Repeat after integration.

```sh
cargo test -p slip_cli --lib --test migrate_run --no-fail-fast -- wp550 wp551 protocol::
cargo test -p xtask --test corpus_migrate -- wp550_harness wp463_harness
```

- `forward-state` → `wp551_accepted_pair_is_withdrawn_with_its_only_ambiguous_reader`
- `absent-member` → `wp551_replaced_member_withdraws_the_compound_without_claiming_a_reader_reset`
- `base-ignored` → `wp551_published_step_requires_the_actual_range_copy_source_and_claim_key`
- `wrong-claim` → `wp551_published_step_requires_the_actual_range_copy_source_and_claim_key`
- `trial-readers` → `wp551_accepted_pair_is_withdrawn_with_its_only_ambiguous_reader`
- `loose-subset` → `wp551_readers_come_only_from_the_kept_joint_reset`
- `recheck` → `wp551_accepted_pair_is_withdrawn_with_its_only_ambiguous_reader`
- `empty-image` → `wp550_changed_call_in_instantiation`
- `credit-withdrawal` → `wp550_trace_generations_keep_their_own_accepted_set_and_row_count`
- `all-withdrawn` → `wp551_accepted_pair_in_another_file_stays_in_the_published_count`
- `curve` → `wp550_harness_keeps_the_generation_trace_on_both_paths`

## WP-552 · narrow pins and replay

`handover/wp552` · `2e7a4e7f6e1598e70ffcd9cc25afd214c604c4b2` is the standalone port, above `45cc0df2a` and `3fd584c2c`. Build the review branch on the integrated WP-551 first. Preserve the final-state accounting added separately in WP-551. Re-run `cargo test --no-fail-fast -p slip_cli --lib --test migrate_run -- wp550 wp551 wp552 protocol::` before strict Clippy, lint, preflight, default-mode comparisons and hosted checks. Do not submit an experimental join.

**Decision rules**

- A rejected reader of the current control seeds a request through a recorded site, declaration, tie, uneditable definition or namespace opening. A qualified use alone does not prove an opening. Close the moving subjects under ties, indivisible writes and threatened lookup routes that worked before. Sharing a cut alone does not bind all declarations together.
- Combine equal closed families and their requesters. Close the union again with retained pins. Two separately safe choices can jointly remove the last lookup route. List new dependencies in `trial_additions`. Split a failed batch between whole families only. A single regressing family can grow once from the newly rejected subjects. Never retry the same closed set.
- `crates/slip_cli/src/migrate_run/sweep/control/pins.rs:257–258` defaults the cap to floor(owned / 100). For 7,698 this is 76. An over-cap singleton gets `closure_over_cap` and no verify round. The forward stage never hard-pins. Spend a pin judgment only with another available for file withdrawal. A trial map is not a committed pin.
- `pins.rs:317` restores a prior nomination over a missing or base-only entry only after validating the original reader, directive owner, position and write. Preserve a fresh offer, claimed slot, joined site or dropped site. The old early return for any existing site caused a late proposal after the trial had already been judged.
- `pins/replay.rs:30,50,65`. A pair requested through a file-scope directive can lack any nominee spelling ladder. Check the physical directive, path and free slot. Replay the exact accepted deltas as a unit. Restore its prior frame on failure. Distinguish a unit retired by the trial's own subjects from a lost unit. A single lost element forbids judging. `trial_declined: lost_element` must identify it, without spending a comparison.
- `pins.rs:368–471`, `resume_pins`. Fill omitted reader verdicts conservatively. A new rejected reader is a regression. With equal rejected sets, new rows also count against the trial. Only a strict improvement with no regressed reader can advance the control. Check the plan and publication gate. Record the attempt in tier2 and tried even after decline. Restore the retained map before file withdrawal. A file reset can help if the old bindings are still available. It can also create many diagnostics when dependencies have moved. Judge it in either case.

**Measurements that distinguish the two replay failures**

| Experiment | Observed result |
| --- | --- |
| 45 · `dabd17498` | Families alone. J24 withdrew 4,543 entities and went from 5 to 370 rejected readers. Forward and withdrawal images alternated through J28. Stopped externally, no final result |
| 46 · `f24548e08` | With WP-560, KnownBits cleared from J12. The MicrosoftDemangleNodes.cpp retarget at 682..693 went from 1/1 confirmed to 0/1 blinded on map 2. Maps 2–7 were trial plans. J26 withdrew 4,543, 4 to 370 rejected. No publication |
| 49 · `0f15443d3` | Base-only replay fixed the 682 site across map 2. Function.cpp line 75 lost its file-scope pair between J19 and J20 although three Intrinsic pairs survived. 6 to 538 Function diagnostics. The first fix did not cover absent nominee ladders |
| 53 · `66ab55769` | Pair replay without a nominee ladder. At J4 line 75 retained both roots. Function had 29 rows including 20 qualified old-root failures. AArch64 had 60. Stopped at J19 to release capacity. This is not evidence of publication |
| 54 · `5a815b9eb` | Added requester-aware placement. HashBuilder cleared and Function fell to 9 at J2. The aliases were then removed, detailed below |

**Controls.** Keep `wp552_type_and_operator_stay_in_one_trial`, `wp552_hidden_friend_never_splits`, the unchanged old driver, closure-over-cap, growth-once, generated definition and opening twins. The old base-only guard was killed by `wp552_pin_replan_recovers_the_accepted_follower_over_a_base_only_site`. Owner, reader, ambiguity, fresh offer, joined, claimed and dropped mutations were killed by `wp552_replay_requires_the_same_directive_owner_and_nominating_reader`. The later checks are `wp552_pin_trial_keeps_the_file_scope_pair_requested_by_rebuilt_uses`, `wp552_pair_replay_uses_the_directive_record_and_requires_a_free_slot` and `wp552_lost_and_retired_elements_are_distinct_at_the_trial_gate`. Mutate back to requiring a spelling ladder for every pair and check that the real trial fails. Keep occupied-slot, vanished-directive and genuinely retired-nominee controls.

The no-anchor mutation was also run on WP-552 tree `a3553277a`. It made `wp552_pin_trial_keeps_the_file_scope_pair_requested_by_rebuilt_uses` fail at `wp552.rs:353` with `trial_declined=lost_element` and null verify round. The restored tree passed the focused run, strict CLI checks, formatting, lint and preflight.

## WP-553 · #412 · narrow round 7

`handover/wp553` **bd52b850399293cf7470b4f5d704b3250b3dd6c8** is one commit on `7e215d4612d79d4562eb35aeab33f8d9a1da6912` (round 6). Use that single change on `work/553-pending`. Defer the main merge to landing. Paths below are relative to `crates/slip_cli/src/migrate_run/`.

| Finding | In the snapshot | Evidence |
| --- | --- | --- |
| F19 | `pending/tests/files.rs:22,40,56` | `wp553_equal_spans_in_two_files_are_two_edits` kills comparing only offsets in `old != point`. `wp553_an_opener_at_the_same_offsets_of_another_file_accounts_for_nothing` kills offset-only opener equality. `wp553_a_charge_at_the_same_offsets_of_another_file_accounts_for_nothing` kills dropping the file from `g.source(image) == source`. |
| F20 | `pending/tests/reports.rs:221` | `wp553_section_52_must_hold_exactly_the_causes_of_section_44` compares strict subsets in both directions (skipped alone vs other and skipped). Replacing `causes.into_iter().eq(&p.pending.causes)` by either one-way containment failed separately. |
| F21 | `passes.rs:100`, `blame.rs:50`, `pending/tests/reports.rs:362` | Removed the redundant check of the very row just observed. `check_pending` is test-only. Independently malformed adoption digest and applied data remain controls. Remove the obsolete claim of production status-70 fault injection from the PR text. |
| F22 | Accepted separately | No change in round 7. |

Preserve the pass distinction from round 6. Intermediate comparison reads the adopted input survey. Flat final and replay comparisons read T(0). Reading T(0) mid-pass and reading adopted offsets at the final gate are opposite faults.

**Checks at bd52b8503.** Formatting, 40 focused tests, all five independent mutant failures with source restored, 329 library tests and 99 selected migration tests passed. Strict checking was interrupted. Lint and preflight remained. Run `cargo clippy -p slip_cli --all-targets -- -D warnings`, `cargo xtask lint`, `cargo xtask ci --step preflight`. Reproduce coverage with `cargo test -p slip_cli --lib -- migrate_run::pending` and `cargo test -p slip_cli --test migrate_run -- wp553 wp477 wp476 wp474 wp471 wp466`. Confirm the PR tip still equals the parent before fast-forwarding. Update the PR evidence and verify all nine hosted jobs on the exact tip before submitting round 7 once.

### Landing rehearsal only

`handover/wp553-landing` **c8c50daec7ba989285dcee208e49a79f14d4aa5a** merges **round 6** with `1e23e3be7`. It excludes bd52b8503. Only the whitespace check ran. Recreate these three resolutions on the eventual reviewed head and landing base.

* `blame.rs:33–36` keeps main’s public stringized, directives and directive_sites indexes. Keep the private typed `pending_sites: BTreeMap<Digest, Option<super::pending::Survey>>` to distinguish missing evidence.
* `passes.rs:493` creates one named `verify_diagnostics::Evidence` for placement. Pass `Some(&mut placement)` alongside the sites and `super::pending::survey(basis.tracks)` for T(0). Use the returned verdict.
* `sweep.rs:1446–1450` uses `self.survey.pending(id)` in the pass. Preserve `pending = Some(round)` for the checkpoint flush. Omit the second `publication::verdict_of` classification.


## Alias trials and reopened namespaces · diagnosis only

**Hold implementation until experiments 57 and 59 are evaluated.** This issue is separate from WP-550’s doubled destination. The failure here needs the old nomination restored when an alias makes the old namespace visible again.

* Experiment 56, `29051dc8a`, generated outputs owned. J4 had 397 clean readers out of 398. HashBuilderTest.cpp:274 had a Changed string at 9647..9662. A trial adding `namespace llvm { using ::mason::StringRef; }` in StringRef.h at line 924 cleared that reader but increased the rejected count from 1 to 253. J2 and J5 each had 254 Removed and 254 Added directive observations. The 2,795-entity family exceeded the pin cap of 76. Withdrawing 56 file writes also failed to improve the result. Six judgments, no publication.
* FSUniqueIDTest.cpp:12 originally nominated llvm. The trial left only `using namespace ::mason;` while StringRef.h reopened llvm. The digest observed a real missing nomination. In `crates/slip_digest/src/ns_refs.rs:1382–1419`, `directive_occurrence` requires the staying view for a partial target. `id != staying` returns None. The one-sided `no_pair` label alone does not identify the failed predicate. PR #376’s logic is already present. No separate #355 change was added for control 2.
* Experiment 54, `5a815b9eb`, generated outputs read-only. J2 installed StringRef and StringLiteral at StringRef.h:34227 in After/2 and After/3. J3 retained only StringRef. J4 retained neither and the slot disappeared. Fifteen other readers with Removed/Added observations cleared, HashBuilder failed again and Function.cpp had 32 rows. A trial checkpoint showing both aliases does not establish that both were committed to the final image.

**Where to change if authorized.** Paths on `29051dc8a` under `crates/slip_cli/src/migrate_run/`.

1. `sweep/control/proposals.rs:355–489` forms ordinary soft units and predicted aliases. `site_offers:493–535` builds the retreat’s measured alias offer separately. Both use `sweep.rs:855` for cuts. A legal cut proves placement only.
2. At proposal construction, before committing to `Unit::one(d)`, identify every affected observer of the reopened file, including clean readers. Re-evaluate the directive form against the proposed projection. A reader retaining both views needs the original nomination and a destination companion. Use the recorded route and ownership checks at `proposals.rs:191` and `blame/directives.rs:82` and the WP-558/560 form rules. Decline when evidence or a free slot is missing.
3. Carry all required deltas together through installation (`proposals.rs:63–100`) and exact reapplication (`apply_units:173`). Judge, isolate and undo the entire group. Ensure a bisected trial cannot keep only the alias or only its companions. Preserve the clean-reader regression check and the digest rule. Controls should cover an unaffected observer, a reader gaining a second root, a conflicting slot, and an actual binding change under both nominations.


## WP-558 · #413 · destination-only directive trial

`handover/wp558` **aa2f95c320c06c975ccf3ab2f4ecb8b9a565c2ce** · `work/558-review` · round 4 submitted after nine green jobs, run 51053756868. Leave this reviewed tip alone pending the verdict. It builds on #410.

After the typed lookup miss on the old root, require a known moving view for every witness under the **current** projection, excluding pins, withdrawals and shared holds. The stale initial-plan read was reproduced at engine level only. No accepted end-to-end counterexample was found. A missing or ambiguous witness must withhold the proposal.

Round 4 changed tests and specification only. In `crates/slip_cli/src/migrate_run/sweep/control/new_only/trials/witnesses.rs:300–349`, keep F9’s mixed witnesses in wire order with the stayer in either position, and F10’s missing-unit and two-unit cases. F11 distinguishes keyed and keyless reopenings, including five lookup-dependent cases. All seven mutants failed their tests. F12 was accepted unchanged. Preserve the exact companion check when joining the doubled-directive fix.


## WP-560 · #415 · opening before the directive

`handover/wp560` **dc1a99c65c1c7b31f2825b9789b15d33fcc69f61** · `work/560-review` · round 3 approved, dependent on #413. The tested merge is tests-only `576a4947f` plus #413 at **10fd15e1a**, one round behind aa2f95c32. Recheck that ancestry at landing. The third trial requires a common lexical owner and a recorded opening token after both earlier forms failed. Preserve the `--no-namespace-anchors` control.

`crates/slip_cli/tests/migrate_run/wp560.rs:369–388,452` covers the qualified late reopening with the switch on and off, plus reader disagreement in both source orders. Keep `wp560_readers_must_agree_on_the_file_anchor_in_either_order`, the wrong companion write and the exact skip until the opening is live. F2/F11–13 mutants all died, F2 in both CLI and engine. 758 tests passed, none ignored. F14–16 unchanged.


## WP-556 · offer evidence and placement

`handover/wp556` **5a815b9eb3b20ef19ded002cc3dbd138441651b7** · experiment 54 on top of `66ab55769`. Keep the measurement join separate from a review delta on #410. The single-judgment offer capture is `probes/556-job50-site-offers` at `3ef2add80`, with lookup evidence at `probes/556-job50-unlocated` (`d1b8d90fc`). All 426 unattributed rows had locations. The 424 generated carets overlapped none of 9,137 recorded sites. Both Function.cpp carets mapped to unchanged bytes without a covering site. Never extract names from diagnostic text.

**Part 1 ran.** `crates/slip_refactor/src/relocate/requalify/alias_cuts.rs:58,89` checks real visible closes and recorded local cuts before the use. `crates/slip_cli/src/migrate_run/repairs.rs` joins requesters. Keep `tests/migrate_run/wp556_placement.rs:11,49,80` for a private cut before an include, a close visible to both readers and a stringized argument before its containing member. Experiment 54 established placement at J2, with subsequent losses described above.

**Part 2 held.** The 60 FEAT diagnostics concern unqualified unscoped enumerators in generated text inside a qualified definition. The old 107764d22 probe missed the enclosing route. At ec5500e90 the written reference for Feature is Unqualified / Complete / EnumConstant legacy::sub::Feature, first_path Absent, directives empty. The co-located tokenless Builtin / NotInScope row is a different record. If resumed, use one judged using-declaration per unscoped name. Keep scoped, qualified and explicit-directive controls. Wait for the generated-output ownership decision and the corrected pin before building this.


## WP-526 · pattern strings · experiment 59

* `handover/wp526` **e1d2a8c79d7f6d85e82141cf96651b4ec8cd153a** is the isolated measurement change. `handover/wp526-control` **584cdbc3cad63085acb358bb79d1ff63d5263cbd** adds that rule to `29051dc8a` at Kiln ec5500e90, with generated outputs owned. No #355 transplant.
* `handover/wp526-probe` **4584702965a5a2c51fab22f71d56d083933c0b39** at Kiln a47d8ce95. Run `cargo run -p slip_cli --example wp526_holders` for the reproducer in `crates/slip_cli/examples/wp526_holders.rs:39`. It compares condition initializer and standalone static member template calls at both roots. Pass the migration store and observer hex as the two positional arguments for a real replay. The old probe is `probes/job59-holders-ec` at `b5e19fa19`.
* HashBuilderTest.cpp:273–274, ExprId(141157), all 411 observer inputs matched. At ec5500e90 the list is empty, exact false, NonBodyOccurrence, verdict Unknown. At a47d8ce95 it is exact with no inexact reason. DeclId(95018) is Deferred. DeclIds 125561, 125623, 125697, 125759, 125833 and 125895 are Unknown. Aggregate verdict **Unknown**. The reduced static member template reproduces the six Unknown holders even in the standalone form.
* `crates/slip_digest/src/relax_str.rs:419` requires exact, nonempty and aggregate **Deferred**. Both probes fail that gate. Six relaxed instantiated bodies do not certify the primary template. Keep the Unknown rejection and the independent mixed-pack control at `probes/526-mixed-pack`. The front-end issue is filed. Wait for the static member template decay fix and the pin dependencies #414 and #419. Replay the exact observer first. No control-3 branch was built.


## WP-511 · #371 · next after F

`handover/wp511` **46551f6137124f947b8f897556cb01aa11ecbf8d** is the reviewed alias tip itself. There is **no resolved scratch merge** in this snapshot. The previous PR base is `work/530`. Rehearse against the actual top of F, then present the resolution before pushing anything. The following is a conflict map and proposal only.

`git merge-tree --write-tree --name-only 46551f613 1e23e3be7` gives 12 conflicted files. Line numbers refer to the marker tree from that command. Unless prefixed otherwise, paths are under `crates/slip_cli`.

| File and line | Reason and proposed resolution |
| --- | --- |
| `src/args.rs:659` | Main moved the site-ladders flag. Register it once and keep the alias opt-out. |
| `src/migrate_run.rs:596` | Initialize the alias bank and the sweep trace. The bank counts only surviving published entries. |
| `src/migrate_run/blame.rs:268` | Preserve kept pre/post component ranges for unedited names, with delivery false on these ordinary intervals. Keep main’s separate delivery records and bounds. |
| `src/migrate_run/repairs.rs:417,434` | Use current coordinates and retain the direct-key set for audit. Enrich the existing record with import metadata, created sites and spelling. Check the returned Choice against F2. |
| `src/migrate_run/sweep.rs:757` | Audit the proposed element before the forwarder/alias early continue. A trial alias must not fall through into a hard pin. |
| `src/migrate_run/sweep.rs:1827,2589` | Port only the live-alias collection, report and result fields to the active finish function (main line 1715). The old duplicate reads obsolete shared_writes. Keep held causes, withdrawal_start, the corruption control and both test modules. |
| `tests/migrate_run.rs:2578` | Register both alias suites alongside the census, recheck and later suites. |
| `tests/migrate_run/wp463_ladders.rs:903,2061` | Compare names before moving code. WP-466 cases were split into their own module. Preserve the terminal-unit and qualified-placement controls and the reviewed repair order without duplicating the old helper. |
| `tests/migrate_run/wp476_passes.rs:113` | Plain stringization now starts early. Preserve the discarded-paste fixture for the pin path and measure the plain variant at the actual join. |
| `crates/slip_reduce/src/fold/physical.rs:405` | Both sides consume the same next counted section, one for old components, enumerators and names, one for friend writers. Check the paired writer even if it merged cleanly. Match the exact order, keep friends last and check truncation, trailing bytes and a mixed round trip. |
| `xtask/src/corpus.rs:71,82`, `xtask/src/corpus/migrate.rs:51`, `xtask/src/corpus/targets.rs:45` | Combine the opt-out with the newer command synopsis, including passes and target options. Check forwarded arguments. |

Keep `wp511_forced_undo_marks_only_the_discarded_pass_undone` (`passes.rs:1001`) and `wp511_unpublished_round_drops_an_alias_still_in_the_last_bank` (`migrate_run.rs:4341`). The latter requires alias_count zero even with a populated bank and fails when the overlay-presence guard is forced true. Keep the two-reader, replay-discard, published-round and overload controls. Recheck every test name against both actual parents.


## Approved PRs with conflicts against main

Each row is a direct `git merge-tree --write-tree --name-only HEAD 1e23e3be7` result, exit 1. Counts include inherited conflicts. Resolve lower layers first and repeat on the next real parent. Approval does not release a dependency or authorize a push. Paths without a crate prefix start in `crates/slip_cli/`. M denotes `src/migrate_run/`, T denotes `tests/migrate_run/`.

| PR · head | Files | Main intersection and review hazard |
| --- | ---: | --- |
| #355 · `c1c561e236` | 13 | `src/migrate_run.rs`, M/{judge,pending,sweep,sweep/publication_tests}.rs, `src/verify_job.rs`, `tests/verify_wrong_images.rs`, the four verify files below and spec/{model,verify}.md. Preserve the returned verdict and pending comparison from #412 while accounting for both sides of each cleared nomination exactly once, including uncapped totals. Depends on #412. |
| #374 · `5802b483ee` | 1 | `src/worker.rs`. Discovery exit vs captured paste evidence. See F1. |
| #373 · `f69a7ae42f` | 6 | `src/args.rs`, M/{repairs,sweep}.rs and T/{wp466_wraps,wp476_passes,wp489_stepback}.rs. F2 adds changes outside the direct conflicts because it merges F1. |
| #371 · `46551f613` | 12 | Exact hunks in the WP-511 section above. |
| #375 · `d41b6cde90` | 10 | `src/{args,migrate_run,worker}.rs`, M/{repairs,sweep}.rs, T/wp463_ladders.rs, physical.rs and the three xtask sources below. Keep unqualified route evidence and every skip reason, including already_tried, across the discovery split and repair cursor. |
| #377 · `b8e85aed79` | 26 | Common files below. Reconcile created insertion votes, their requesting sites and retargeted directives with the current direct/follow ledger. Depends on #373 and #376. |
| #378 · `a4a3d8ef84` | 27 | Common files plus `tests/wp463_retirement.rs`. Preserve shadow advertisement and the one-repeat limit in the newer judge loop. |
| #379 · `0f3f0f461f` | 31 | Common files plus the five opening files below. Anchor slot translation in M/passes/creations.rs must preserve live origins and exact post-image units. |
| #382 · `f31d8ce4cd` | 31 | Same files as #379. Preserve bounded turns for split halves and independent trials when integrating the newer sweep scheduling. |
| #384 · `bdfc82ce73` | 31 | Same files as #379. Preserve isolation by element identity and the actual uncharged reader on rollback. |
| #386 · `63f1b9e955` | 30 | #379 files except M/passes/creations.rs. Unnamed-anchor macro arguments must retain the recorded offer in the joined worker and fold. |
| #389 · `4206cc94fe` | 31 | #386 files plus `Cargo.toml`. A missing birth context requires retry. It cannot cast a hard-pin vote. |
| #395 · `a36eea5d75` | 31 | #386 files except `crates/slip_reduce/src/fold.rs` and `xtask/tests/corpus_migrate.rs`, plus M/sweep/evidence.rs, `src/verify_diagnostics.rs` and `crates/slip_digest/src/records.rs`. Combine mapped diagnostic identity and own-site progress with placement evidence. #388 is parked. |
| #408 · `772fbaedc4` | 35 | #379 files plus the four evidence files below. Preserve reader snapshots, per-proposal files and regression suspects. Check for duplicated base-image section decoding. |
| #411 · `80a249048a` | 35 | Same files as #408. Preserve per-expansion judgments and one name-level alias for a shared macro-body spelling. |
| #415 · `dc1a99c65` | 35 | Same files as #408, inherited through the control branch. Recheck directive forms and lexical owner data after #413, still in review at the handover. |

**Common files (26).** The repeated conflicts span parser options, the judge and sweep APIs, the nomination outcome and counters, physical facts, reorganized tests and corpus usage strings.

* `src/{args,migrate_run,verify_cmd,verify_job,worker}.rs` and M/{blame,judge,repairs,sweep}.rs.
* `tests/{migrate_run,verify_job}.rs` and T/{wp463_ladders,wp466_wraps,wp476_passes,wp489_stepback}.rs.
* `crates/slip_reduce/src/fold/physical.rs`, `crates/slip_verify/{src,tests}/{outcome,run}.rs`, `spec/{migrate,verify}.md`.
* `xtask/src/{corpus,corpus/migrate,corpus/targets}.rs` and `xtask/tests/corpus_migrate.rs`.

**Five opening files.** M/passes/creations.rs, T/wp438_judge.rs, `crates/slip_reduce/src/fold.rs`, `crates/slip_refactor/src/relocate/wrap.rs`, `spec/landed/migrate/WP-476.md`. These joins touch translated insertions, physical declaration data, wrap boundaries and pass expectations.

**Four evidence files.** `tests/wp463_retirement.rs`, `crates/slip_kiln/src/parse.rs`, `crates/slip_model/src/formats/shard.rs`, `crates/slip_refactor/src/relocate/requalify/rows.rs`. Inspect snapshot parsing, section order and friend declarator filtering together. A clean textual merge of another file does not establish agreement between its producer and consumer.
