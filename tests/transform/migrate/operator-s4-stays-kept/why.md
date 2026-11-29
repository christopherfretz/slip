09 §4 S4, §6.2 R6b (i), §5.1 M4: an owned non-member operator whose only
root-namespace associated type (`legacy::Dep`) stays is kept in `legacy` by S4,
so callers keep `a + b` via ADL.
Pre-image: read-only `legacy::Dep`; owned `legacy::operator+(Dep, Dep)` and
`legacy::caller()` adding two `Dep` values.
Post-image: `operator+` stays in `legacy` (M4), `caller()` moves to `acme` with
`legacy::Dep` (R4) and keeps `a + b` (R6b (i)). Wrong edit: moving `operator+`
into `acme` breaks `a + b`.
