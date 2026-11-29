09 §7 U2, §19 (review 1 `s03_using_split`): `using legacy::f;` names both
staying `f(A)` and moving `f(B)`, and `acme` already declares `f(T) == 3`;
splitting into `using legacy::f; using acme::f;` would bring in `acme::f` and
change `user::g()` from 1 to 3.
Expected refusal: `refuse(using_captured)` at `a.cpp:10:1` pinning
`legacy::f(legacy::B)`. Wrong edit (`s03`'s naive `POST`): fails `static_assert`.
