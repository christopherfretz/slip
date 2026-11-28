09 §5.3 `inline_mismatch`: moving a non-inline namespace `legacy::v1` into a
destination where `acme::v1` is already declared `inline` (or the reverse, see
`shape-inline_ns`) is refused because the two views disagree on inline-ness.
Pre-image: `dep/acme_inline.h` declares `acme::inline namespace v1`; `a.cpp`
declares non-inline `legacy::v1::S`.
Expected refusal: `refuse(inline_mismatch)` at `a.cpp:3:1` pinning `legacy::v1::S`.
