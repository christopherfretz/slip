09 §4 S4, §6.2 R6b (i), §19 (review 1 `s10_s4_assoc_ns`): S4 requires `home(f)`
to equal an associated entity's namespace (`legacy` for `Stream`, `acme::sub` for
`Mine`), not merely the same side; moving `operator<<` to `acme` matches neither,
so S4 keeps `operator<<` in `legacy` with `caller()`.
Pre-image: read-only `legacy::Stream`; owned `sub::Mine`, `operator<<`, pinned `caller()`.
Post-image: `sub::Mine` moves to `acme::sub::Mine`; `operator<<` and `caller` stay
in `legacy` (M4), `s << m` kept. Wrong edit (`s10`'s naive `POST`): moving
`operator<<` to `acme` fails to compile (`no viable overloaded '<<'`).
