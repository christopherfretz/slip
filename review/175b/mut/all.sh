#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175b
B=/Volumes/AgentWork/slip-helper/.build/review-175/b
cd "$W" || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
for t in "slip_reduce --test fold" "slip_model --test migrate" "slip_refactor --test relocate_fold"; do
  name=$(echo $t | tr ' ' '_')
  cargo test -p $t > $B/base.$name.log 2>&1
  echo "BASE $t exit $?" >> $B/base.txt
done
bash $B/mut/run.sh M2_factsless_shard_saw_nothing M3_root_omits_observers M4_root_omits_policy M5_changed_skips_residents M6_changed_skips_blocks M7_remap_ignores_basis_id M9_runs_ignore_barriers M10_runs_ignore_bytes M11_s2_ignores_moves M12_staynamespace_nothing_ok F_B1_nested_stayers_uncounted F_MF1_key_by_entity F_MF3_residents_unfiltered F_SF1a_kept_by_reason_count F_SF2b_virtual_ignored O1_no_mixed_propagation O2_nested_movers_uncounted O3_nested_skipped_uncounted O5_no_pattern_extent O6_unit_stops_at_first_class O7_containment_strict_close O8_runs_only_at_root > $B/mut/run.out 2>&1
echo ALLDONE >> $B/base.txt
