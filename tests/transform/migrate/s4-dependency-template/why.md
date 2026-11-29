09 §4 S4 (a), §5.1 M4, §6.2 R3: for a specialisation of a dependency's template
(`legacy::DepBox`), ADL associates the template's namespace (`legacy`), which
stays; moving `legacy::hash_value` to `acme` would match neither `legacy` nor
`acme::sub`, so S4 (a) keeps `hash_value` in `legacy` with no ADL call.
Pre-image: read-only `legacy::DepBox<T>`; owned `legacy::sub::Mine` and
`legacy::hash_value(const DepBox<sub::Mine>&)`; qualified call (no ADL use).
Post-image: `sub::Mine` moves to `acme::sub::Mine`, `hash_value` stays in `legacy`
(M4) with `acme::sub::Mine` (R3). Wrong edit: moving `hash_value` to `acme` is
caught by bytes only (S4 (a) keeps it for unrecorded ADL; the qualified call is R3's).
