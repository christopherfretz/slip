09 §4 S4, §6.2 R6c, §5.1 M4 (M4-R2 companion to review 2 `shape-rangefor_begin`):
`begin` and `end` are in S4's default `adl-hook` list, so owned `begin`/`end` for
read-only `legacy::DepRange` stay in `legacy` and the range-for survives.
Pre-image: read-only `legacy::DepRange`; owned `legacy::begin`/`end` and `sum()`.
Post-image: `begin`/`end` stay in `legacy` (M4), `sum()` moves to `acme` with
`legacy::DepRange` (R4) and keeps `for (int x : r)`. Wrong edit: moving
`begin`/`end` into `acme` fails to compile.
