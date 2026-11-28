09 §4 S4, §6.2 R6b (i), §5.1 M4 (review 1 `s10`): S4 checks whether `home(f)`
equals the namespace of an associated entity (not merely the same side); moving
`legacy::operator<<(Stream&, const sub::Mine&)` to `acme` matches neither `legacy`
nor `acme::sub`, whereas staying in `legacy` matches `Stream`, so S4 keeps it.
Pre-image: read-only `legacy::Stream`; owned `legacy::sub::Mine`, `operator<<`,
and pinned `legacy::caller()` invoking `s << m`.
Post-image: `sub::Mine` moves to `acme::sub::Mine`; `operator<<` and `caller` stay
in `legacy` (M4) with `acme::sub::Mine` (R4). Wrong edit: moving `operator<<` to
`acme` fails to compile (`no viable overloaded '<<'`).
