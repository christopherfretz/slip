09 §4 S4: for a specialisation of a dependency's template (`legacy::DepBox`),
ADL associates the template's namespace (`legacy`), which stays; when `Mine` is in
`legacy::sub` (moving to `acme::sub`), moving `legacy::hash_value` to `acme` would
match neither `legacy` nor `acme::sub`, so S4 keeps `hash_value` in `legacy`.
Pre-image: read-only `legacy::DepBox<T>`; owned `legacy::sub::Mine` and
`legacy::hash_value(const DepBox<sub::Mine>&)`; global ADL call.
Post-image: `sub::Mine` moves to `acme::sub::Mine`, `hash_value` stays in `legacy`
(M4) with `acme::sub::Mine` (R4). Wrong edit: moving `hash_value` breaks ADL.
