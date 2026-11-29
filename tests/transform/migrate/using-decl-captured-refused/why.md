09 §7 U2 (review 1 `s03`): splitting `using legacy::f;` into `using acme::f;`
would bring in pre-existing `acme::f(T)` template, changing `f(C{})` from 1 to 3;
U2 therefore refuses `using_captured` pinning the mover named by the declaration.
Pre-image: read-only `legacy::f(A) == 1` and `acme::f(T) == 3`; owned
`legacy::f(B) == 2`; `user::g()` calls `f(C{})` (`== 1`).
Expected refusal: `refuse(using_captured)` at `a.cpp:10:1` pinning
`legacy::f(legacy::B)`. Wrong edit: splitting fails `static_assert(user::g() == 1)`.
