# A candidate that was considered and not chosen

A call loses (or gains) an overload candidate that selection did not choose.
The program means the same, but `slip verify` reports the template
arguments and substitutions that only this candidate needed.

- `cases.py`: 27 programs, each a read-only header and the source before and
  after. `attack.py`: 11 more, every one with a different result after the
  edit (a friend defined, a value fixed, or an object registered while the
  losing candidate was considered). `python3 run.py <slip> <out dir> [case]`
  compiles and runs both sides and verifies the edit; for `attack.py` change
  the import in `run.py`.
- `mutant-kiln.patch` (Kiln 99ed7d73d) and `mutant-slip.patch` (Slip
  22ecf96c83) are a prototype, not a proposal for the code: Kiln also marks
  what only viable, not chosen candidates used, and passes the marks through
  variable template initializers. Everything is off unless `SLIP_MUT` is set.
  `SLIP_MUT=opsev,marks,notchosen,varnode` accepts the equal programs by
  outcome and none of those whose result changes.

`10b`, `a7` and `a8` are refused only by `derived_only_pre` (an emitted
definition that is gone), so no rule may waive that finding.
