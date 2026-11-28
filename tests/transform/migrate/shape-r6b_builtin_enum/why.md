09 §15.1 MF7, §6.2 R6b (ii) (review 2 `r6b_builtin_enum`): `opcapture(F)` applies
to built-in operator selections on class/enum operands too; moving `Bits` and
`g()` into `acme` exposes `acme::operator|` (a greedy template with a bare
template parameter), which beats built-in `|` and changes `r | w` from 3 to 11.
Pre-image: read-only `acme::operator|` template; owned `legacy::Bits` and `g()`.
Expected refusal: `refuse(operator_captured)` at `a.cpp:4:30` pinning
`legacy::Bits, legacy::g()`. Wrong edit (shape's naive `POST`): fails
`static_assert(g() == 3)`.
