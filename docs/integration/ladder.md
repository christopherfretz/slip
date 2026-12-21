# Ladder integration checks

This branch records changes to tests when combining the reviewed layers.
Paths below are relative to `crates/slip_cli/tests/migrate_run/`. Each row
belongs with the named layer when the stack lands.

| Layer | File and test | Earlier expectation | Combined expectation and reason |
| --- | --- | --- | --- |
| #329 with #330 | `wp463_ladders.rs` · `wp466_hard_pin_closes_over_the_separate_specialisation` | Two direct diagnostic hard pins | One stringized use pins the primary. The other key stays by the same-side identity tie. Both keys belong to the single repair and the same judge comparison. |
