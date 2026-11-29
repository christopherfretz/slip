09 §6.2 R2(b): an unqualified name found by ordinary lookup with no directive
is kept when `E` and `ctx(p)` both move (and its first identifier is not captured).
Pre-image: owned `legacy::x == 7` and `legacy::f()` returning `x`; global
`extern_v == 2` outside the rule root is also read unqualified.
Post-image: both `x` and `f()` move to `acme`, and `x` and `extern_v` stay
unqualified (R2(b)). Wrong edit: qualifying `x` as `legacy::x` fails to compile.
