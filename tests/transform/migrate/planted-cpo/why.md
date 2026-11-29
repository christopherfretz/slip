09 §1.3 O5, §6.2 R6a (ii), R4: a planted customisation-point object
(`acme::cpo_fn`) in `pre/dep/` is a non-function on `g()`'s new chain, turning off
ADL; R6a (ii) therefore fails and R4 qualifies `legacy::cpo_fn(d)`.
Pre-image: read-only `legacy::Dep`, `legacy::cpo_fn(Dep) == 1`, and CPO
`acme::cpo_fn` returning `2`; moved `legacy::g()` returns `cpo_fn(d) == 1`.
Post-image: `cpo_fn(d)` becomes `legacy::cpo_fn(d)`. Wrong edit: keeping
`cpo_fn(d)` invokes `acme::cpo_fn(d) == 2`, failing `static_assert(acme::g() == 1)`.
