WP-192 named fixture: a translation unit with multiple `using namespace`
directives builds the per-unit directive token table in one single pass
(`m4.s0.directive_table_passes == 1`; counter also asserted in
`crates/slip_refactor/tests/relocate_survey.rs::survey_directive_table_one_pass`
and `crates/slip_cli/tests/migrate_survey.rs`).
