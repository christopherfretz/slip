09 §6.2 R6b (i), §16 KM1: a C++20 rewritten comparison (`!=` rewritten to
`!(a == b)`) is checked on its chosen `operator==`; when `Val` and `operator==`
move together to `acme`, `home(operator==) == home(Val)` and `!=` is kept.
Pre-image: owned `legacy::Val` and `legacy::operator==(Val, Val)`; global
`legacy::Val{1} != legacy::Val{2}`.
Post-image: `Val` and `operator==` move to `acme`, `!=` stays untouched.
Wrong edit: failing to associate `Val` for rewritten `!=` refuses `operator_split`.
