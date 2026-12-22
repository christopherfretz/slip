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
