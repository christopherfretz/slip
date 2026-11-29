09 §6.2 R6a (iii), §6.4 (review 1 `s01_vector_targ_arrival`, self-contained
without `<vector>`): `acme::process(C&)` is a greedy template in `home(process)`.
Pre-image: owned `legacy::T` and `legacy::process(const lib::vector<T>&) == 1`;
read-only `acme::process(C&) == 2`; global `call()` returns `process(v) == 1`.
Expected refusal: `refuse(adl_captured)` at `a.cpp:8:10` pinning
`legacy::process(const lib::vector<legacy::T> &)`.
Wrong edit (`s01`'s naive `POST`): qualifying `acme::process(v)` still selects the
greedy template and returns 2, failing `static_assert(call() == 1)`.
