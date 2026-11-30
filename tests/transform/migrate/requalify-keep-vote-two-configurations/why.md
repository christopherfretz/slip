09 §3.4, §6.2 R2(0), R4, §11.3; `edits.md` §5.4: `keep` is an explicit vote,
and a `replace` claim colliding with a `keep` claim is `contested`.
Pre-image: with `-DLOCAL_X`, `X` resolves to local `X` (R2(0) votes `keep`); in
the default config, `X` resolves to read-only `legacy::X` (R4 votes `legacy::X`,
with moving holder `legacy::g()` as its subject, never read-only `legacy::X`).
Expected refusal: `refuse(contested)` at `a.cpp:7:10` with `pin legacy::g()`.
Wrong edit: both `X` are 1, so writing `legacy::X` still compiles and passes
`static_assert`, but silently changes the referent in `-DLOCAL_X`.
Settled by M4-R1a (WP-195 fix round 1, Addendum N-E2; `spec/migrate.md` §8.3,
OPEN-1): a `contested` site pins the rejected `replace`'s moving subjects, so
staying `legacy::g()` cures the refusal in the next round.
