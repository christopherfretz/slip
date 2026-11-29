09 §15.1 MF8, §7 U1 (`unpaired`), §6.2 R4 (review 2 `udir_qualified`): U1 (ii)
scans every identifier token after the directive in the translation unit,
including qualified names in other files (`::Foo` in `a.cpp`); because `Foo` is
declared in `acme` and appears outside `use.h`, pairing `using namespace acme;`
is unsafe (`unpaired`).
Pre-image: `dep/foo.h` declares `legacy::Foo` and `acme::Foo`; `use.h` has
`using namespace legacy;` reaching owned mover `mover()`; `a.cpp` writes `::Foo`.
Post-image: no `using namespace acme;` is inserted; `mover()` in `use.h` is
qualified `acme::mover()` (R4) and `a.cpp` is unchanged. Wrong edit (shape's
naive `POST`): inserting `using namespace acme;` makes `::Foo` ambiguous.
