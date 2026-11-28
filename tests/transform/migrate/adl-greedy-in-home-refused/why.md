09 §6.2 R6a (iii), §6.4 (review 1 `s01`): when a greedy function template
lives in `home(E)`'s closure (`acme::process(C&)`), even qualifying to
`acme::process(v)` offers the template, which beats `process(const Vec<T>&)` for
a non-const lvalue and changes 1 to 2.
Pre-image: read-only `acme::process(C&) == 2`; owned `legacy::T` and
`legacy::process(const lib::Vec<T>&) == 1`; global `process(v)`.
Expected refusal: `refuse(adl_captured)` at `a.cpp:8:10` pinning
`legacy::process(const lib::Vec<legacy::T> &)`.
