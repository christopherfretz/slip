09 §1.3 O5, §6.2 R6b (ii): a planted greedy operator template
(`acme::operator+(const T&, const T&)`) in `pre/dep/` puts `operator+` into
`opcapture(F)`; moving `legacy::Mode` and `sum()` into `acme` would hijack
built-in `A + B` (3 becomes 99), so R6b (ii) refuses `operator_captured`.
Expected refusal: `refuse(operator_captured)` at `a.cpp:4:32` pinning
`legacy::Mode, legacy::sum()`. Wrong edit: moving both fails `static_assert`.
