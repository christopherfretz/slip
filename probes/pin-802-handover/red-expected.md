# The 30 tests that are red on purpose

For `wip/802-trial` ea6016e2bc4dc937f141ed62a2400ef38f0b7440, with its trial pin of Kiln. That commit has had no hosted run. The list
comes from the hosted run of its parent line, 4931d8fe39e4c8d013bd99915c942928dd4893aa: 31 red tests, these 30 and `pitfalls`, whose row
`n55-unresolved-name-against-a-resolved-one/good` was turned afterwards. Any other red name is a finding.

At another pin the list has to be read again: it says what the trial pin gives.

## Waits for Kiln WP-6640 (21)

The argument in front of the failure in a partial specialization of a variable template counts:

- `attempts::failed_adl_lookup_carries_the_associated_namespace` (`slip_digest`, `subst_partial_match`)
- `failed_attempts::complete_failed_alias_default_and_nttp_type_are_compared` (`slip_digest`, `subst_additional_kinds`)

A member behind a failed qualifier counts (`slip_cli`, `verify`):

- `failed_lookup::a_built_in_operator_beside_an_empty_destination_is_refused`
- `failed_lookup::a_function_behind_a_failed_operand_is_refused`
- `failed_lookup::a_function_declared_behind_the_use_is_refused_however_it_is_declared`
- `failed_lookup::a_function_declared_behind_the_use_is_refused_however_the_check_is_used`
- `failed_lookup::a_function_in_another_namespace_of_the_move_is_refused`
- `failed_lookup::a_function_in_the_destination_of_a_second_line_is_refused_only_beside_the_first`
- `failed_lookup::a_function_in_the_namespace_the_class_leaves_is_refused_beside_the_destination`
- `failed_lookup::a_function_the_unit_declares_behind_the_use_is_refused`
- `failed_lookup::a_lookup_that_many_directives_lead_to_is_refused`
- `failed_lookup::a_right_image_is_refused_if_a_dependency_opens_the_destination`
- `failed_lookup::an_image_that_every_compiler_changes_is_refused`
- `failed_lookup::an_operator_of_the_destination_beside_a_built_in_one_is_refused`
- `failed_lookup::known_wrong_gcc_looks_a_name_up_where_clang_does_not`
- `failed_lookup::one_program_of_each_family_ends_the_same_at_the_other_standards`
- `failed_lookup::the_same_programs_are_accepted_if_nothing_else_opens_the_destination`

One of the two WP-6640 places; which one is not listed per test (`slip_cli`):

- `wp318_verify_compares_complete_failed_matches` (`verify`)
- `wp291_member_pointer::wp291_wp4282_variable_partial_member_pointer_is_refused` (`verify`)
- `wp493::wp493_e_bitmask_in_inline_member_default` (`verify_job`)
- `wp493::wp493_e_bitmask_in_inline_member_local` (`verify_job`)

## Waits for an answer of the front end on another lost certificate (4)

Not one of the two places of WP-6640.

- `wp386_k2_optional_eq_verified_since_kiln_wp5139` (`slip_cli`, `verify_wrong_images`): lost with Kiln WP-5745. A right image, accepted
  on main, is refused (libstdc++ 14, C++17, level 19).
- `wp391_nested_attempts_left` and `wp391_nested_outer_callee_changed` (`slip_cli`, `verify_wrong_images`): lost with Kiln WP-5745, a
  `void_t<Op<Args...>>` specialization. Refused before and after.
- `cases::render_wp221_libcxx_class_traits_has_xxx` (`slip_cli`, `relocate_render_verify`): a partial specialization that a macro writes.
  Verified on main, accepted by outcome here.

## Right programs that the trial pin loses (5)

All in `slip_cli`, `migrate_run`. At the submit, each one that the front end has not answered becomes a `known_loss_…` test that asserts
the loss exactly (the rule is in `docs/wp/WP-802.md`, "Right programs that the new pin loses").

- `failed_lookup::wp802_an_unrelated_function_in_the_destination_is_published`: Kiln WP-5745, by build
- `wp630_kept_root::wp630_a_trait_whose_failed_attempt_vanishes_moves`: Kiln WP-5745
- `wp630_known_base::wp630_known_loss_a_harmless_dependent_base_keeps_the_file`, form `ordinary`: Kiln WP-5792, by changelog
- `wp630_known_base::wp802_a_specialization_whose_base_hides_nothing_moves`: Kiln WP-5792, by changelog
- `wp630_known_base::wp802_an_alias_that_no_specialization_rebinds_moves`: Kiln WP-5792, by changelog
