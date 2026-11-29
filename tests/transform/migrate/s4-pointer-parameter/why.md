09 §4 S4 (a), §5.1 M4: ADL associates classes through pointer parameter types;
owned `legacy::hash_value(const Dep*)` (default `adl-hook`) stays in `legacy`
by signature alone even with no ADL call (isolating S4 (a) from S4 (b)).
Pre-image: read-only `legacy::Dep`; owned `legacy::hash_value(const Dep*)` and
mover `legacy::other()`; qualified `legacy::hash_value(&d)` (no ADL use).
Post-image: `hash_value` stays in `legacy` (M4), `other` moves to `acme`.
Wrong edit: moving `hash_value` to `acme` is caught by bytes only (S4 (a) keeps
`hash_value` for ADL uses no observer records; the qualified call is R3's either way).
