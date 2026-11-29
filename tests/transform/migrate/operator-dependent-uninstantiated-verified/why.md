09 §5.1 M1, §6.2 R6b, §20 (WP-178 ruling 3): companion to
`operator-dependent-uninstantiated-not-refused` without any `acme::operator+` on
the destination chain; an uninstantiated type-dependent operator is never refused
`operator_unknown`, and with no found-set change it verifies cleanly with no
residue.
Pre-image: uninstantiated owned `legacy::twice<T>` returning `a + a`.
Post-image: `twice<T>` moves to `acme` (M1), `a + a` kept, `state verified`.
