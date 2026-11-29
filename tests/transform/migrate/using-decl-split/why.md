09 §7 U2: when `using legacy::f;` names functions on both sides and `acme`
does not already declare `f` pre-image, U2 splits it into `using legacy::f;` and
`using acme::f;` on a new line with the first's indentation.
Pre-image: read-only `legacy::f(A) == 1`; owned `legacy::f(B) == 2`; global
`C1`/`C2` convert to `A`/`B` (no ADL to `legacy`/`acme`); `user::g()` uses `f`.
Post-image: `using legacy::f;` followed by indented `using acme::f;`. Wrong
edits: respelling to `using acme::f;` alone fails `f(C1{})`; keeping alone fails
`f(C2{})`.
