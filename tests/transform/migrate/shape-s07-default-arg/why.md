09 §6.2 R4, R6a, §5.1 M4 (review 1 `s07_default_arg`): a default argument is
a written reference in its function's unit; when `h` stays (S3) and `kD`, `Tag`,
`pick` move to `acme`, `kD` and `Tag` are qualified by R4 while `pick(acme::Tag{})`
stays unqualified by R6a (i) (`home(pick) == home(Tag) == acme`).
Pre-image: owned `kD == 4`, `Tag`, `pick(Tag) == 5`, pinned `h(int a = kD, int b = pick(Tag{}))`.
Post-image: `h` wrapped at end (M4) with `acme::kD` and `pick(acme::Tag{})`;
`static_assert(legacy::h() == 9)` holds.
