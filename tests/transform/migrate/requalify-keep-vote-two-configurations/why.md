09 §3.4, §6.2 R2(0), R4, §11.3; `edits.md` §5.4: `keep` is an explicit vote,
and a `replace` claim colliding with a `keep` claim is `contested` with `pin none`.
Pre-image: with `-DLOCAL_X`, `X` resolves to local `X` (R2(0) votes `keep`); in
the default config, `X` resolves to read-only `legacy::X` (R4 votes `legacy::X`).
Expected refusal: `refuse(contested)` at `a.cpp:7:10` with `pin none`.
Wrong edit: both `X` are 1, so writing `legacy::X` still compiles and passes
`static_assert`, but silently changes the referent in `-DLOCAL_X`.
From WP-193 fix round 4 (OPEN-1, `spec/migrate.md` §8.3) a `contested` site
of a namespace migration pins the rejected `replace`'s subjects: this
expectation's `pin none` holds only if M4-R1a's requalification claim has no
subject; M4-R1a settles it.
