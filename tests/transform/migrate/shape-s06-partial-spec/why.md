09 §4 S1, §5.1 M3, §6.2 R4 (review 1 `s06_partial_spec`): a partial
specialisation of read-only `DenseMapInfo` and an owned definition of read-only
forward-declared `Fwd` form a maximal run of two S1 stayers, wrapped together by
M3 in `legacy` while `Mine` and `g()` move to `acme`.
Pre-image: read-only `DenseMapInfo<T>` and `class Fwd;`; owned block with `Mine`,
`DenseMapInfo<Mine<T>*>`, `Fwd`, and `g()`.
Post-image: run wrapped in `legacy` with `acme::Mine` (R4); `g()` qualifies
`legacy::DenseMapInfo<Mine<int> *>::v` (R4) and keeps `Mine` (R2(b)).
