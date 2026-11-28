09 §1.3 O5, §6.2 R6a (iii): a planted greedy `acme::hash_value(T&) == 2`
template in `pre/dep/` lives in `home(legacy::hash_value)` (`acme`); for non-const
lvalue `k`, `acme::hash_value(T&)` beats `acme::hash_value(const Key&) == 1`, so
R6a (iii) refuses `adl_captured`.
Expected refusal: `refuse(adl_captured)` at `a.cpp:10:10` pinning
`legacy::hash_value(const legacy::Key &)`.
Wrong edit: moving to `acme` fails `static_assert(g() == 1)`.
