# Ladder integration checks

This branch records changes to tests when combining the reviewed layers.
Paths below are relative to `crates/slip_cli/tests/migrate_run/`. Each row
belongs with the named layer when the stack lands.

| Layer | File and test | Earlier expectation | Combined expectation and reason |
| --- | --- | --- | --- |
| #329 with #330 | `wp463_ladders.rs` · `wp466_hard_pin_closes_over_the_separate_specialisation` | Two direct diagnostic hard pins | One stringized use pins the primary. The other key stays by the same-side identity tie. Both keys belong to the single repair and the same judge comparison. |
| #352 with #337 | `wp471_repair.rs` · `wp471_refuted_forwarder_falls_through_to_co_location`, `wp471_co_locates_a_split_overload_family_at_the_refused_site` | Final site shows two rejected spellings | Both rungs and the unsuccessful original are still recorded. Co-location pins the target, so the single fresh map sees an unedited original with zero candidates. The pin and the prior map retain `spell_rejected`. |
| #352 with #337 | `wp471_convergence.rs` · `wp471_valid_declarator_for_a_different_class_is_refuted` | Confirmed original in a published image | The mistaken binding still refutes rung one. Replanning with the class pinned produces the original tree. The reader sees no edit and the checked base is verified with no publication changes. |
| #352 with #330 and #337 | `wp466_wraps.rs` · `wp466_specialisation_shares_the_primary_cut` | Trial wrap and one redundant diagnostic | The primary definition collides with the existing variable and the specialization also fails. A unit and a site both request the same two hard pins. One fresh map wraps that pair together and moves both independent functions. |
| #352 with #330 | `wp466_wraps.rs` · `wp466_refuted_multi_cut_trial` | The bad trial stayed withdrawn with its entire opening | The bad wrap is still refuted and its subject pinned. A new plan encloses both kept runs and qualifies `::legacy::S` inside the intervening mover. |
| #332 with #329 and #352 | `wp463_ladders.rs` · `wp465_macro_opens_namespace_and_specializes_the_pinned_primary`, `wp489_stepback.rs` · `wp489_macro_opens_namespace_and_specializes` | Two diagnostics and two same-side pins at the unedited specialization, then a policy-equivalent replan | The proposal at the namespace token of `IS_SEQUENCE` moves the specialization with the primary, partial and explicit specialization in one checked pass. A stringized reference supplies a separate pin trigger for the policy-equivalence oracle. |
| #352 with #332 | `wp468_body.rs` · `wp468_yaml_specialisation_collision_refutes_the_definition` | The fresh map omitted the refuted definition from the site list | Both subjects of `IMPL` are pinned at rung one by the edited diagnostic for the duplicate specialization. The fresh map records `physical_stay`. A rung-zero claim with zero candidates retains the input needed to verify the base, including the original rung-one refutation. |
| #352 with #340 | `wp476_passes.rs` · `wp476_two_observers_gain_the_repaired_macro_from_the_banked_tree`, `wp476_header_only_second_pass_reads_both_banked_sources`, `wp476_shared_replan_cannot_spend_a_fifth_choice_at_four` | Four choices in pass one, nine total sweeps for the gain | Pinning `f` changes the image against which `h` is judged. The new map must try rung one again. Its rejected rungs are 1, 1, 2 across both maps. At four choices withdrawal confirms the base. At five the rooted `::acme::h` wins and the banked tree releases `FUN`, taking ten sweeps. |
| #352 with #340 and #337 | `wp476_passes.rs` · `wp476_disagreeing_readers_keep_and_list_the_contested_macro` | Both final site lists show `contested` after four choices | The first map and co-location pin record the contest. Both passes refute the trial and its original. After co-location the fresh maps see the unedited `FUN`. The fifth choice again releases only `h` and pass two gains nothing. |
| #357 with #337 and #352 | `wp495_census.rs` · `wp495_a_moved_definition_cannot_cover_a_held_declaration` | The declaration of `y` stayed while its definition moved, with `stay_not_honoured` in the census | Both attempted declarators are rejected at the same written name. The second diagnostic pins the split key. The fresh map keeps both declarations in `legacy` with `S6:pin` and moves only the independent `z`, just as when `y` was pinned from the start. |
| #337 with #329 | `../wp463_retirement.rs` · `wp463_wrong_map`, `wp463_matching_map` | Withdrawal removed two namespace writes. The unrepaired `legacy::choose(t)` triggered the diagnostic. | WP-471 proposes `acme::choose(t)` on rung one, so the call succeeds and the old fixture never checks the map. A namespace-sensitive `static_assert` in `choose(int)` now triggers an unattributed diagnostic in both comparisons. WP-465's withdrawal removes three writes, the two openings and the call. A wrong map abandons the pass and a matching map confirms the restored call. |

## Earlier probe failures

The 24-test census probe at `0f4e56863` on `f8189aec7` had five failures.
The retirement modes above run in a separate test binary.

| Test | Cause |
| --- | --- |
| `wp465_macro_opens_namespace_and_specializes_the_pinned_primary` | The macro opening now moves with the primary, removing the diagnostic that used to trigger the pin. |
| `wp468_definition_refuted` | After the pin the fresh map omitted the stationary macro delivery, leaving no file for the terminal comparison. |
| `wp468_yaml_specialisation_collision_refutes_the_definition` | The fresh map retained the definition as a zero-candidate `physical_stay` site where the test expected no site. |
| `wp468_refuted` | The declaration note pointed into an invocation argument in another file. Missing the link to the replacement token charged the whole unit instead of the definition site. |
| `wp495_a_moved_definition_cannot_cover_a_held_declaration` | The definition moved away from the declaration of `y`. The driver exhausted the spelling choices without pinning the split key and withheld the independent `z` too. |

## Temporary exclusions on the integration branch

Each owning layer restores its tests. The combined head must run all ten before landing.

- WP-500 · `wp463_ladders.rs` · `wp465_out_of_line_member_holds_the_partial_from_its_header` — Unowned directive diagnostics freeze the reader.
- WP-500 · `wp489_stepback.rs` · `wp489_nomination_reader_gets_both_directive_edits` — An unowned directive diagnostic blocks the replan.
- WP-500 · `wp489_stepback.rs` · `wp489_member_and_mover_in_different_readers` — An unowned directive diagnostic blocks the cross-reader replan.
- WP-501 · `wp468_body.rs` · `wp468_yaml` — A macro-list delivery is missing from the census.
