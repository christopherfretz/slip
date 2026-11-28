09 §15.1 (`stays()`), §4 S4, §5.1 M4, §6.2 R6c (review 2 `rangefor_begin`):
`begin` and `end` are in S4's default `adl-hook` list and their parameter type
`legacy::DepRange` stays (S1), so S4 keeps `begin` and `end` in `legacy` while
`sum` moves to `acme`.
Pre-image: read-only `legacy::DepRange`; owned `begin`, `end`, and `sum` using
range-based `for`.
Post-image: `begin`/`end` stay in `legacy` (M4), `sum` moves to `acme` with
`const legacy::DepRange &r`, and range-`for` finds `legacy::begin`/`end` by ADL.
Wrong edit (shape's naive `POST`): moving `begin`/`end` to `acme` fails to compile.
