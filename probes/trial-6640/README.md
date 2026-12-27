# Trial of WP-6640 ahead of its landing

The submodule is at a25cc530fd9d (head of the front end's pull request 2059, 5 commits on the pin). NOTHING WAS BUILT OR RUN YET.

Question: which of the 21 tests that wait for WP-6640 turn green, and does any other of the red or turned tests change? A wrong image that no
row refuses any more comes first. The lines, to be run in this checkout with the recipe's `env.sh` and `g++-16` on the path:

```
slip_test -p slip_digest --test subst_partial_match
slip_test -p slip_digest --test subst_additional_kinds
slip_test -p slip_digest --test head_coverage
slip_test -p slip_cli --test verify -- failed_lookup wp318 wp291 completed_class injected_friend
slip_test -p slip_cli --test verify_job -- wp493
slip_test -p slip_cli --test verify_wrong_images -- wp386 wp391
slip_test -p slip_cli --test relocate_render_verify -- render_wp221 render_wp232r wp234_holds wp319
slip_test -p slip_cli --test migrate_run -- failed_lookup wp630 kept_callee header_included_twice derived_rows reflected_template_argument
```
