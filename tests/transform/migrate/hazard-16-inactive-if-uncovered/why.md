03 §7 hazard 16, 09 §9.4, `edits.md` §8.4: code inside an inactive `#if 0`
conditional group is parsed by no observer, so it is never edited and yields
`verified_with_residue` with residue `not_compiled` at the `#if 0` token,
while active code migrates cleanly.
Pre-image: owned `legacy::mine == 3`; active `static_assert` and `#if 0` group
mentioning `legacy::mine`.
Post-image: active code moves to `acme::mine`; `#if 0` group stays untouched.
