09 §5.3 `inline_mismatch`, §19 (review 2 `inline_ns`): moving `inline namespace v1`
into `acme` where dependency `dep/acme_v1.h` already declares non-inline
`acme::v1` would produce ill-formed C++ ("cannot be reopened as inline").
Pre-image: read-only `acme::v1` (non-inline); owned `legacy::inline namespace v1`
declaring `S`.
Expected refusal: `refuse(inline_mismatch)` at `a.cpp:3:1` pinning `legacy::v1::S`.
Wrong edit (shape's naive `POST`): renaming `legacy` to `acme` is rejected by clang.
