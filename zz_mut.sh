#!/bin/bash
# Runs the WP-189 review mutants one at a time in the rev-189 worktree.
WT=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-189
OUT=/Volumes/AgentWork/slip-helper/.build/review-189
cd "$WT" || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-189
SUM=$OUT/mut_summary.txt

gi() { echo "slip_digest --test gpat -- $1"; }
gl() { echo "slip_digest --lib -- gpat::tests::$1"; }
vr() { echo "slip_verify --test relaxed -- $1"; }

declare -A T
T[M1]="$(gi s6_2_closed_variable_other_byte_and_no_ns_rule_rejected)"
T[M1b]="$(gi s6_2_closed_variable_other_byte_and_no_ns_rule_rejected)"
T[M2]="$(gl join_set_entries_rejects_mismatched_found_set)"
T[M3]="$(gl encode_sel_row_distinguishes_kind_and_flags)"
T[M4]="$(gi s6_2_rewritten_flag_rejected)"
T[M5]="$(gi s6_2_sel_multi_spec_and_spec_swap_rejected)"
T[M6]="$(gi s6_2_sel_multi_spec_and_spec_swap_rejected)"
T[M7]="$(gi s6_2_s12_a_accepted_and_witnessed)"
T[M8]="$(gi s6_2_fact_list_empty_to_nonempty_accepted)"
T[M9]="$(vr step_2r_kills_m8_namespace_rule_not_used)"
T[M10]="$(gi s6_2_condition1_and_condition2_dummy_created_and_unrelated_rejected)"
T[M11]="$(gi s6_2_condition1_and_condition2_dummy_created_and_unrelated_rejected)"
T[M12]="$(gi s6_2_edited_include_shows_global_and_outer_rejected)"
T[M13]="$(gi s6_2_global_hidden_by_destination_and_off_chain)"
T[M14]="$(gi s6_2_global_hidden_by_destination_and_off_chain)"
T[M15]="$(gi adversarial_hider_variants)"
T[M16]="$(vr wp189_unwitnessed_site_produces_residue_and_requires_allow_residue)"
T[M17]="$(vr wp189_witness_fold_per_changed_site_over_run_and_order_independent)"
T[M18]="$(gi s6_2_witness_never_instantiated_covered_and_middle_discarded)"
T[M19]="$(gi s6_2_s6_exclusions_lambda_requires_and_generic_lambda_unevaluated)"
T[M20]="$(vr step_2r_rejects_multiplicity_two)"
T[O1]="$(gl opt2_predicate_qualifying_and_adversarial_non_qualifying)"
T[O2]="$(gl opt2_predicate_qualifying_and_adversarial_non_qualifying)"
T[O3]="$(gl opt2_predicate_qualifying_and_adversarial_non_qualifying)"
T[O4]="$(gi opt2_negative_non_overloadable_strict_and_cond12_enforced)"
T[A1a]="$(gi opt_a_constraint_spine_negative_pairs_strict)"
T[A1b]="$(gi opt_a_constraint_spine_negative_pairs_strict)"
T[A2]="$(gi opt_a_constraint_spine_negative_pairs_strict)"
T[A3]="$(gi opt_a_constraint_spine_negative_pairs_strict)"
OWN_D="slip_digest --lib -- gpat::tests|slip_digest --test gpat"
for x in X1 X2 X3 X5 X6 X7 X8; do T[$x]="$OWN_D"; done
T[X4]="slip_verify --test relaxed"

IDS="${*:-M1 M2 M3 M4 M5 M6 M7 M8 M9 M10 M11 M12 M13 M14 M15 M16 M17 M18 M19 M20 O1 O2 O3 O4 A1a A1b A2 A3 X1 X2 X3 X4 X5 X6 X7 X8}"
for id in $IDS; do
  files=$(python3 -I "$OUT/zz_mut.py" "$id") || { echo "$id APPLY-FAILED" >> "$SUM"; continue; }
  log=$OUT/mut_$id.log
  : > "$log"
  verdict=SURVIVED
  IFS='|' read -ra cmds <<< "${T[$id]}"
  for c in "${cmds[@]}"; do
    echo "== cargo test -p $c" >> "$log"
    # shellcheck disable=SC2086
    timeout 900 cargo test -p $c >> "$log" 2>&1
    rc=$?
    if grep -q 'could not compile\|error\[E' "$log"; then verdict=COMPILE-ERROR; break; fi
    if [ $rc -ne 0 ]; then verdict=KILLED; break; fi
  done
  passed=$(grep -o 'test result: [a-zA-Z]*\. [0-9]* passed; [0-9]* failed' "$log" | tr '\n' ';')
  failing=$(grep -E '^    [a-z0-9_:]+$' "$log" | tr -d ' ' | tr '\n' ',')
  # shellcheck disable=SC2086
  git checkout -- $files
  echo "$id $verdict [$files] {${T[$id]}} $passed fail=$failing" >> "$SUM"
done
echo "ALLDONE" >> "$SUM"
