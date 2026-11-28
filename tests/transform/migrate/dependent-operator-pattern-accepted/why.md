09 §6.2 R6b (iii), R9, §12.3 G-pat (review 1 `s12` (a)): a dependent `a == b`
in a moving template has a differing pattern found set because `acme::operator==`
is on the new chain, but the recorded instantiation `same<N::P>` still selects
`N::operator==` by ADL, so R6b keeps `a == b` and G-pat accepts the pattern.
Pre-image: `N::P` with `N::operator==` (found by ADL); read-only `acme::operator==`;
owned `legacy::same(T, T)`. Post-image: `same` moves to `acme`, `a == b` kept.
(No `refuse(dependent)` interim variant: `a == b` needs no edit; needs G-pat.)
