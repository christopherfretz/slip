09 §1.3 O5, §6.2 R6b (iii): a planted non-template `acme::operator==` in
`pre/dep/` does not enter `opcapture(F)`; `Mine == Mine` is kept and verified by
digest equality when `Mine` and `legacy::operator==` move together to `acme`.
Pre-image: read-only `acme::Other` with `acme::operator==(Other, Other)`; owned
`legacy::Mine` and `legacy::operator==(Mine, Mine)`.
Post-image: both move to `acme`, `==` kept, `static_assert` holds.
