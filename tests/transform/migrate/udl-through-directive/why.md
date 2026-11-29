09 §6.2 R6b, §7 U1, §8 (`operator""_x`): a literal operator found through
`using namespace legacy::literals;` survives when U1 retargets the directive to
`using namespace acme::literals;`.
Pre-image: owned `legacy::literals::operator""_m`; global `using namespace
legacy::literals;` and `(5_m).v == 5`.
Post-image: directive retargeted to `acme::literals`, `5_m` kept by R6b.
(Note: 09 §17.5 lists this under M4-R2; directive retargeting also requires M4-R4.)
