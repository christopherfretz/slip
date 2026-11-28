09 §6.2 R6b (ii) (M4-R2 companion to review 2 `shape-r6b_builtin_enum`):
`opcapture(F)` applies to built-in operator expressions with enum/class operands;
a greedy `acme::operator|` template beats built-in `|` and changes 3 to 11.
Pre-image: read-only `acme::operator|(E, E) == 11`; owned `legacy::Bits` and
`legacy::g()` returning `R | W` (`== 3`).
Expected refusal: `refuse(operator_captured)` at `a.cpp:4:30` pinning
`legacy::Bits, legacy::g()`. Wrong edit: moving both fails `static_assert(g() == 3)`.
