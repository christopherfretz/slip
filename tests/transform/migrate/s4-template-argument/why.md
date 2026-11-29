09 §4 S4 (a), §5.1 M4: ADL associates classes appearing as template arguments
of a parameter type; owned `legacy::hash_value(const other::Box<Dep>&)` stays in
`legacy` by signature alone with no ADL call (isolating S4 (a) from S4 (b)).
Pre-image: `other::Box<T>`, read-only `legacy::Dep`; owned `legacy::hash_value`
and `legacy::other_fn()`; qualified `legacy::hash_value(b)` (no ADL use).
Post-image: `hash_value` stays in `legacy` (M4), `other_fn()` moves to `acme`.
Wrong edit: moving `hash_value` to `acme` is caught by bytes only (S4 (a) keeps
`hash_value` for ADL uses no observer records; the qualified call is R3's either way).
