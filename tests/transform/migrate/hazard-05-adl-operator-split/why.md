03 §7 hazard 5, 09 §6.2 R6b (i): an operator (`==`) found by ADL where the
operand type (`legacy::Val`) moves to `acme` while read-only `legacy::operator==`
stays in `legacy` cannot be qualified in place and is refused `operator_split`.
Pre-image: read-only `legacy::operator==(const T&, const T&)`; owned `legacy::Val`;
global `legacy::Val{3} == legacy::Val{3}`.
Expected refusal: `refuse(operator_split)` at `a.cpp:7:30` pinning `legacy::Val`.
Wrong edit: moving `Val` to `acme` fails to compile (`invalid operands to ==`).
