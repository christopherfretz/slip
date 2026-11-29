09 §7 U2, §5.1 M1, §6.2 R4: a name found through a using-declaration is kept
only when the using-declaration and `ctx(p)` are on the same side; otherwise it
is qualified by R4 to the underlying entity.
Pre-image: read-only `dep/dep.h` puts `using ext::helper;` inside `namespace
legacy`; owned `legacy::caller()` calls `helper()` and moves to `acme`.
Post-image: `using ext::helper;` stays in read-only `legacy`, while moved
`acme::caller()` qualifies `ext::helper()` (R4).
Wrong edit: keeping `helper()` unqualified in `acme::caller()` fails to compile.
