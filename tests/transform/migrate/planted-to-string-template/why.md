09 §1.3 O5, §6.2 R6a (iii): a planted greedy `acme::to_string(T&) == 2`
template in `pre/dep/` lives in `home(legacy::to_string)` (`acme`); for non-const
lvalue `x`, `acme::to_string(T&)` beats `acme::to_string(const Item&) == 1`, so
R6a (iii) refuses `adl_captured`.
Expected refusal: `refuse(adl_captured)` at `a.cpp:10:10` pinning
`legacy::to_string(const legacy::Item &)`.
Wrong edit: moving to `acme` fails `static_assert(g() == 1)`.
