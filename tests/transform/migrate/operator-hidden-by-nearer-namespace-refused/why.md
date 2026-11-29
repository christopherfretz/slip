09 §6.2 R6b (i), §11.3 (review 1 `s12` (b)): `same<N::P>` found global
`::operator==(N::P, N::P)` by ordinary lookup; moving `same` to `acme` places
unrelated `acme::operator==(Q, Q)` nearer on the chain, hiding the global one.
Pre-image: read-only `N::P`, global `::operator==(N::P, N::P)`, and
`acme::operator==(Q, Q)`; owned `legacy::same(T, T)`.
Expected refusal: `refuse(operator_split)` at `a.cpp:5:12` pinning `legacy::same`
(the callee is outside `legacy`, so §11.3 pins `ctx(p)`). Wrong edit: moving
`same` to `acme` fails to compile (`invalid operands to binary expression`).
