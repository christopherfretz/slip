09 §8, §5.1 M3, §7 U1, §6.2 R6b (review 1 `s05_externc_udl`): read-only
`extern "C" int c_fn(int)` stays in `legacy` (S1) and its owned redeclaration is
wrapped by M3; `M` and `literals::operator""_m` move to `acme`, U1 retargets
`using namespace legacy::literals;`, and `5_m` keeps its callee.
Pre-image: read-only `legacy::c_fn`; owned block holding `M`, `c_fn`, `literals`.
Post-image: `c_fn` wrapped in `legacy`, directive retargeted to `acme::literals`.
