# State: a type stays with a function that is found through it

This branch keeps a rule of the judged control that has been taken out of
WP-726, for a package of its own. It is not finished.

## Where it is

- The rule: `out_of_reach` and its use in `stay`
  (`crates/slip_cli/src/migrate_run/sweep/control/stay.rs`), `Rows::refuted`
  (`control/compare.rs`).
- Commits: e7234a8596 (the rule), 2376286253, 716beec537, e591a5ab1d and
  0791b051fa (tests of older packages whose end changed).
- Tests: `tests/migrate_run/refused_openings_reach.rs`, and
  `only_an_error_or_a_difference_refutes_a_reader` in `control/tests.rs`.
- Rules: `spec/landed/migrate/WP-726.md`, "A function that stays with its
  opening can lose its callers", and one sentence in `WP-636.md`.

## What is open

The review's programs are on `probes/review-566r2`.

1. **It can hold back more than the engine does without it.** After any refuted
   reader, every type through which a function that stays could be found stays,
   all at once and before the unit that the error names. Nothing gives them
   back. `zz_an_error_that_names_a_unit_does_not_keep_six_types_back`: 1 of 14
   units move instead of 7. A second program: 1 of 6 instead of 4.
2. **The name of another reader's header changes the end.** `reach_lost` has one
   row for each function and type, that of the first file by name, and the rule
   asks if the rejected reader reads that file. It needs the rows of all files.
   `zz_the_name_of_a_header_of_another_reader_changes_nothing` (`0f.h`).
3. Conditions without a test: the file of the function
   (`zz_a_type_of_a_file_that_the_rejected_reader_does_not_read_moves` can be
   taken as it is), a function without a key (`Pinned`, `Fixed`), the filter
   `refuted` where it is used, `!moved`, the edits of the control image, and only
   the rejected readers.
4. "The function stays" and "the type moves" say the same for a row of
   `reach_lost`. One of them can go.
5. Only the engine has this step, so it can publish where the ladders do not.
   The texts have to say so.

## How a stay could be given back

The pins go to the next plan as one set, so the set from before the stay can be
restored. That part is small. The report must then not name the types as kept.
The rest is not:

1. **When.** "The next judgment rejects the same reader" is too coarse. In some
   programs the type has to stay and the reader is rejected again for the next
   error. The type would be taken back there though it is needed.
2. **Trying the types again after each named unit** can cost one more judgment
   for each stay. The last stay of the budget, for all that the rejected readers
   read, comes sooner then. So "never moves less than without the rule" does not
   hold by that alone.
3. **Only if the errors of the reader are the same as before** fits both kinds of
   program, by reading and not by a run. It is no guarantee: if one of six types
   helps, the other five stay too. It needs a comparison of the errors of two
   images, which does not exist.

And the search ends today since each plan keeps more units. A plan that gives
units back needs another argument for that.
