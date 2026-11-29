09 §6.2 R6b (iii): a non-template `acme::operator==` is not greedy and does
not enter `opcapture(F)`; `Mine == Mine` is kept and proved by digest equality.
Pre-image: read-only `acme::Other` with non-template `acme::operator==(Other, Other)`;
owned `legacy::Mine` and `legacy::operator==(Mine, Mine)` called in `legacy::g()`.
Post-image: `Mine`, `operator==`, and `g()` move to `acme`, keeping `a == b`.
Wrong edit: applying R5's identifier capture to operators refuses `a == b`.
