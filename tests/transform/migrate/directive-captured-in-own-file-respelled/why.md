09 §7 U1 (ii), §6.2 R5 (c4), R4: when a post-directive token matching an
identifier in `acme` is a reference in the directive's own file `F` that R4 can
respell, U1 is still safe: `using namespace acme;` is paired and the reference
joins `capture(F)` (c4) and is respelled.
Pre-image: global `helper() == 1`, read-only `acme::helper() == 2` and
`legacy::dep == 10`; owned `legacy::mine == 20`; `g()` uses `dep`, `mine`, `helper()`.
Post-image: `using namespace acme;` paired and `helper()` becomes `::helper()`.
Wrong edit: pairing without qualifying `::helper()` makes `helper()` ambiguous.
