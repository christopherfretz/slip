09 §3.4 ("No silent non-voters"), §3.5, §6.2 R2(0), R4: `keep` is an explicit
vote so a configuration where `X` is local does not yield silently to one where
`X` is `legacy::X`.
Pre-image: with `-DLOCAL_X`, `X` resolves to local `X` (R2(0) votes `keep`); in
the default config, `X` resolves to read-only `legacy::X` (R4 votes `legacy::X`).
Expected refusal: `refuse(divergent)` at `a.cpp:7:10` pinning `legacy::g`.
Wrong edit: treating `keep` as silence writes `legacy::X`, breaking `-DLOCAL_X`.
