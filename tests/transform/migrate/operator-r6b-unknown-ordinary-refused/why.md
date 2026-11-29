09 §6.2 R6b (U2 interim, item 4), §4 S3, §11.2, §11.3: when an operator with an
unknown associated set (`other::manip`, overload set U2) is found by ordinary
lookup (`Unqualified`) and fails R6b (i) alone, `operator_unknown` carries the
ordinary-lookup pin set of §11.3 rather than `pin none`.
Pre-image: `other::Out` and overloaded `other::manip`; moving `legacy::operator<<`
called inside pinned `legacy::caller()` (stays, S3).
Expected refusal: `refuse(operator_unknown)` at `a.cpp:13:24` pinning
`legacy::operator<<(other::Out, int (*)(int))`.
Wrong edit: moving `operator<<` to `acme` breaks `legacy::caller()`.
