09 §4 S4: an owned operator with no associated type under `legacy`
(`operator<<(other::Stream, int)`) would be found by ADL on neither side, so S4
lets it move with its moving callers (ordinary lookup only).
Pre-image: `other::Stream` outside `legacy`; owned `legacy::operator<<` and
`legacy::use()` invoking `other::Stream{3} << 4`.
Post-image: both `operator<<` and `use()` move to `acme`, keeping `<<`.
Wrong edit: S4 pinning `operator<<` in `legacy` breaks `acme::use()`.
