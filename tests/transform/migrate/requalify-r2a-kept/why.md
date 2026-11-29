09 §6.2 R2(a): a qualified name whose first identifier is not captured and
whose every namespace component still denotes the same namespace on `home(E)`'s
path post-image is kept as written.
Pre-image: read-only `legacy::sub::dep` (stays) and `other::val` (outside root);
moved `legacy::g()` references both with full qualifiers.
Post-image: `g()` moves to `acme`; `legacy::sub::dep` and `other::val` stay
unchanged (R2(a)). Wrong edit: respelling `legacy::sub::dep` to `acme::sub::dep`
fails to compile.
