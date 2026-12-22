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

## A lost candidate inside a partial specialization match

`match.py` (use it as `attack.py`) is one program, reduced from LLVM's
`InstructionCostTest.cpp`, where googletest picks a printer. The match of
`Find<T, decltype(P::print(...)), P, Q...>` substitutes `*os << printable(v)`.
Before the edit `Cost` is in `llvm`, so argument-dependent lookup also finds
`llvm::operator<<`. Its deduction fails (`enable_if<false>`), so it is never
viable and is not chosen. After the edit it is not found. The same friend is
chosen and both programs return 7.

| Slip | Kiln | Answer |
|---|---|---|
| main 427657330 | 8ba0820cd | `not_verified`: r4, unaccounted `partial_match`, 1 key |
| the pin move to | ec5500e90 | the same |
| the next pin move to | a47d8ce95 | the same finding (run on the edit `migrate run` makes for this program with the operator owned) |
| prototype, `SLIP_MUT` unset or all four set | 99ed7d73d + `mutant-kiln.patch` | `not_verified`: r1 `derived_changed` twice |

The prototype's two rows are the failed deduction, which has no pair after
the edit, and the match, which differs in `edges` and is refused as
`place/incomplete UnrecordedSelection`: the overload selection made inside
the match has no record, so nothing says that the failed deduction belongs
to it and that the chosen function is the same. A failed deduction of an
ordinary call is accepted already.
