09 §4 S4: ADL associates classes through pointer parameter types; owned
`legacy::hash_value(const Dep*)` (default `adl-hook`) therefore stays in `legacy`
with read-only `legacy::Dep`.
Pre-image: read-only `legacy::Dep`; owned `legacy::hash_value(const Dep*)` and
mover `legacy::other()`; global `hash_value(&d)` found by ADL.
Post-image: `hash_value` stays in `legacy` (M4), `other` moves to `acme`, and
`hash_value(&d)` still compiles and equals 42. Wrong edit: moving `hash_value` to
`acme` breaks ADL lookup `hash_value(&d)`.
