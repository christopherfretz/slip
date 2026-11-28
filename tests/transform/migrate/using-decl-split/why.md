09 §7 U2: when `using legacy::f;` names functions on both sides and `acme`
does not already declare `f` pre-image, U2 splits it into `using legacy::f;` and
`using acme::f;`.
Pre-image: read-only `legacy::A` and `legacy::f(A) == 1`; owned `legacy::B` and
`legacy::f(B) == 2`; `user` has `using legacy::f;` calling both overloads.
Post-image: `using legacy::f;` followed by `using acme::f;`; both calls survive
unqualified. Wrong edit: respelling to `using acme::f;` alone loses `f(A)`.
