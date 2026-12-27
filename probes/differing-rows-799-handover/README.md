# WP-799: notes and scripts that were not on a branch

`$BUILD` and `$NOTES` in the scripts stand for a scratch directory and for the folder the scripts came from: set them to your own.

- `design-note.md`: the design, with what was read, what was run and what is only noted. Where it differs from `spec/landed/migrate/WP-799.md`, the spec counts.
  Its section 11 takes back what sections 5, 6 and 8 say of `__PRETTY_FUNCTION__`.
- `pr-text-draft.md`: the draft of the PR text. Every figure marked OPEN has not been measured.
- `mutants/`: `mutants.py` edits, tests and restores one place at a time; run it without arguments for all or with numbers for some.
  `result-1.txt` and `result-2.txt` are its two result lists.
- `failed-attempts/`: programs about a failed match that misses a place. `programs.py <empty dir> <kiln>` writes them and dumps the places (`dump.txt`),
  `run.py` runs them (`run.txt`, `run-only.txt`). Sections 2 and 9 of the design note say what they show and what they do not.
