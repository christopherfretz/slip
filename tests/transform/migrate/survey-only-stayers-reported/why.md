`spec/migrate.md` §4.3, §10: every unit an `only` entry binds that stays has a line in
the survey report's `notes:`, with the rule and arm that keep it: `legacy::sys::keep`
(bound by `only legacy::sys::*`, kept by `stay`, S3 arm `policy`) and
`legacy::Traits<int>` (bound by `only legacy::Traits<int>`, kept by S7 with its staying
primary, arm `primary_to_dependent`). `policy bindings:` lists the `only` entries.
