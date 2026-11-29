09 §6.2 R6b (i), §19 MF3 (review 1 `s12_dep_operator_pattern`, case (b)):
`same<N::P>` found global `::operator==(N::P, N::P)` by ordinary lookup; moving
`same` to `acme` lets `acme::operator==(Q, Q)` hide the global operator, so R6b (i)
refuses `operator_split` (case (a) is in `dependent-operator-pattern-accepted`).
Expected refusal: `refuse(operator_split)` at `a.cpp:5:12` pinning `legacy::same`.
Wrong edit (`s12`'s naive `POST`): moving `same` fails to compile.
