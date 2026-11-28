09 §4 S4, §6.2 R6b (i): an operator with no associated type under `legacy`
moves to `acme` (S4); a staying caller in `legacy` that found it only by ordinary
lookup loses it, so R6b (i) refuses `operator_split` pinning `{E}`.
Pre-image: `other::Stream` outside `legacy`; `legacy::operator<<(Stream, int)`
(moves) called from pinned `legacy::caller()` (stays, S3).
Expected refusal: `refuse(operator_split)` at `a.cpp:8:50` pinning
`legacy::operator<<(other::Stream, int)`. Wrong edit: moving `operator<<` breaks `legacy::caller()`.
