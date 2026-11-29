09 §1.3 O5, §6.2 R6a (iii): a planted greedy `acme::swap(T&, T&) == 2`
template in `pre/dep/` lives in `home(legacy::swap)` (`acme`); moving `Base`,
`Derived`, and `swap(Base&, Base&)` into `acme` lets `acme::swap(T&, T&)` win as
an exact match for `Derived&` (changing 1 to 2), even if qualified as `acme::swap`.
Expected refusal: `refuse(adl_captured)` at `a.cpp:17:10` pinning
`legacy::swap(legacy::Base &, legacy::Base &)`.
Wrong edit: moving to `acme` fails `static_assert(g() == 1)`.
