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

- F1 only, `worker.rs`, `map_shard_migrate_plan`. Keep main's early discovery return. Take #374's pasted-argument capture on the regular `physical && judge_sites` path. Preserve the written-declaration extraction and append recorded paste bytes to judge offers only. The early return discharges the old discovery guard.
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
- `blame.rs:515`, `sweep/ledger.rs:306,344`, `sweep/evidence.rs:198,304,330` are the new identity changes. `sweep/evidence/tests.rs` adds the two audit controls. Both synthetic absent choices still compare equal. Production uses the observed choice. Check a missing choice on only one side, storing the wrong evidence round and deleting the observed choice.
- Persistent complaint recipe for the required comparison. Each of two C++20 mains includes the read-only f(T**) header, defines `namespace legacy { template<class T> int f(T*){return 0;} }` and `namespace legacy { inline int* h(){return nullptr;} }`, then includes shared.h from inside namespace sub after declaring namespace acme there. Only the second reader declares `int h();` inside sub::acme. shared.h defines `#define FUN ::legacy::f` then `static int use(){return FUN(legacy::h());}`. Run with `--from legacy --to acme --site-ladders --judge-rounds 5`, empty policy, one job. Before the Choice edit the same complaint persisted at 12 across two base choices with different contexts. Reversion then another hard pin left one mover at J4. The actual #373 and post-edit comparisons are outstanding.
