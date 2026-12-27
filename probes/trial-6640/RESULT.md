# Result of the trial of WP-6640

The code of `work/802-pin` at 76e30ee924 with the front end at a25cc530fd9d. x86_64, clang++ 19, g++ 13, 14 and 16.1. The lines of `README.md` were run whole; no expectation was changed.

- Of the 21 tests that wait for WP-6640, 9 are green and 12 red.
- No program of these lines goes from refused to accepted, but one: `later_class`, below. It ends as on main.
- Three tests outside the 21 that are green at the pin are red here; three that are red there stay red: see "Other tests".

## The 21

"Row" is the first row that differs from the expectation. `X`, `Select` and so on are the match of the partial specialization. "Refused" and "accepted" are what `slip verify` says of the image.

| Test | Now | Row, and its cause | What it asserts |
|---|---|---|---|
| `slip_digest`: `attempts::failed_adl_lookup_carries_the_associated_namespace` | green | | |
| `slip_digest`: `failed_attempts::complete_failed_alias_default_and_nttp_type_are_compared` | green | | |
| `verify`: `wp291_wp4282_variable_partial_member_pointer_is_refused` | green | | |
| `verify_job`: `wp493_e_bitmask_in_inline_member_default`, `…_local` | green, both | | |
| `failed_lookup::a_built_in_operator_beside_an_empty_destination_is_refused` | green | | |
| `failed_lookup::a_function_declared_behind_the_use_is_refused_however_it_is_declared` | green | | |
| `failed_lookup::a_function_the_unit_declares_behind_the_use_is_refused` | green | | |
| `failed_lookup::an_operator_of_the_destination_beside_a_built_in_one_is_refused` | green | | |
| `failed_lookup::a_function_behind_a_failed_operand_is_refused` | red, 11 of 16 programs | `sum`: `X<E>` undecided, was changed. Operand beside the failure | wrong ones refused: still refused |
| `failed_lookup::a_function_in_another_namespace_of_the_move_is_refused` | red, 5 of 7 | `nested_type`: the same | wrong ones refused: still refused |
| `failed_lookup::a_function_in_the_namespace_the_class_leaves_is_refused_beside_the_destination` | red, 5 of 10 | `sum`: the same | wrong ones refused: still refused |
| `failed_lookup::a_function_in_the_destination_of_a_second_line_is_refused_only_beside_the_first` | red, 3 of 4 | `both_opened`: the same | `both_opened` wrong, `empty` right: both still refused. `second_opened`, the known wrong one: verified, now by outcome |
| `failed_lookup::a_right_image_is_refused_if_a_dependency_opens_the_destination` | red, 16 of 31 | `empty`: the same | right ones refused, a stated limit: still refused |
| `failed_lookup::the_same_programs_are_accepted_if_nothing_else_opens_the_destination` | red, 6 of 20 | `operand_sum`: the same | right ones accepted: still accepted, by outcome and not by the records |
| `failed_lookup::one_program_of_each_family_ends_the_same_at_the_other_standards` | red, 8 of 13 at C++17; C++23 not reached | `operand_sum`: the same, and `routes_incomplete_order` as in the next row but two | both kinds: no refused one is accepted |
| `failed_lookup::known_wrong_gcc_looks_a_name_up_where_clang_does_not` | red, 10 of 17 | `source`: the same | known wrong ones accepted: `source` and `ordinary_lookup` by outcome, 8 refused |
| `failed_lookup::a_function_declared_behind_the_use_is_refused_however_the_check_is_used` | red, 1 of 13 | `two_namespaces`: `X<O<E>>` undecided, was changed. WP-6366 | wrong one refused: still refused |
| `failed_lookup::a_lookup_that_many_directives_lead_to_is_refused` | red, 4 of 6 | `incomplete`: `X<E>` undecided, was changed. WP-6366 | wrong with every compiler, refused: still refused |
| `failed_lookup::an_image_that_every_compiler_changes_is_refused` | red, 3 of 6 | `ordinary_lookup_start`: one more undecided row, `X<G>`. WP-6366; `source_start` too. `later_alias_first`: 6 changed and 1 undecided, was 7 changed: the qualifier fails through the key of the alias `al` | wrong with every compiler, refused: still refused |
| `wp318_verify_compares_complete_failed_matches` | red | `Select<X, void, void>` undecided on both sides: `Void<typename T::last>` stands behind the failed argument | its right image: accepted, by outcome. The test stops there; its wrong twin was run by hand and is refused (`changed legacy::X`), with the match undecided |

So the 12 have four causes:

1. An operand beside the failure (`miss(T()) + hit(T())`, `?:`, the comma, a comparison): 8 tests. By the front end's list of intended losses, matched by reading and by the `skipped=1` line of the key of `sum`.
2. **WP-6366, not WP-6640**: a class completed without a name, in `two_namespaces` (`O<E>`), `routes` (`W<int>`), `ordinary_lookup_start` and `source_start` (`KS<int>`). Shown by builds at `d9a3ccf001` and at `d4b16b6945`, the merge of WP-6366: `unaccounted` goes from 1 to 2 (`two_namespaces`, `routes`, `source_start`) and from 0 to 1 (`ordinary_lookup_start`), and does not change for `sum` and `later_alias_first`. WP-6640 takes away the one that was there before.
3. A qualifier that fails through the key of another template: `later_alias_first`. By intent.
4. An argument behind the failed one: `wp318`. By intent.

## Back to main's end: a known wrong image is published

`migrate_run::failed_lookup::known_wrong_gcc_looks_a_name_up_where_clang_does_not_and_it_is_published`, program `later_class`. The pin refuses it, main publishes it, and with WP-6640 it is published again in the engine, the ladders and the ordinary mode, at C++20. The key
`partial:Y<E, void>` has its certificate on both sides (`rows=1 unaccounted=0 cert=1`).

| Compiler, C++17, C++20, C++23 | before | after |
|---|---|---|
| g++ 13, 14, 16.1 | 7 | 9 |
| clang++ 19 | 7 | 7 |

Its right twin is published again too.

## Other tests

| Test | At the pin | Here | Why |
|---|---|---|---|
| `migrate_run`: `known_wrong_gcc_looks_a_name_up_where_clang_does_not_and_it_is_published` | green | red | `later_class`, above. The 17 programs were run by hand in three modes on both builds: no other one changes, and the other 8 that are held stay held |
| `migrate_run`: `wp802_known_loss_an_unrelated_function_in_the_destination` | green | red | the right twin of `later_class` is published. That of `alias` is still lost, in three modes |
| `migrate_run`: `failed_lookup::a_lookup_that_many_directives_lead_to_is_not_published` | green | red | nothing is published before and after. The ladders stop with `reader_not_accepted` and not with `base_verified`, below |
| `verify_wrong_images`: `wp386_k1_…`, `wp386_k2_…` | red | red | the same undecided rows; right images refused |
| `relocate_render_verify`: `render_wp221_libcxx_class_traits_has_xxx` | red | red | the match of `has_pointer<K, void>`; a partial specialization that a macro writes. By intent |

The third, by a run of `complete_order` on both builds: at the pin the match of `X` is undecided in the source and in the image, and the ladders list it as a finding (`DerivedIndeterminate`). Here WP-6640 gives the source its certificate, the image lacks it because of WP-6366, and the ladders list no finding.

All other tests of the lines are green: `slip_digest` `subst_partial_match` (209), `subst_additional_kinds` (34), `head_coverage` (35); `verify` 27 of 39; `verify_job` `wp493` (7); `verify_wrong_images` 3 of 5;
`relocate_render_verify` 112 of 113; `migrate_run` 150 of 153.
