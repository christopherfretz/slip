09 §6.2 R6b, §12.3 G-pat, §20 (WP-178 ruling 3): a type-dependent operator in an
uninstantiated template pattern is never refused `operator_unknown`; moving
`legacy::twice<T>` onto a chain with `acme::operator+(Q, Q)` changes the pattern's
found set with no witness, so G-pat records `pattern_unwitnessed` residue.
Pre-image: read-only `acme::operator+(Q, Q)`; uninstantiated `legacy::twice<T>`.
Post-image: `twice<T>` moves to `acme`, `a + a` kept, `verified_with_residue`
(without `acme::operator+`, the pattern's found set is unchanged and verified).
