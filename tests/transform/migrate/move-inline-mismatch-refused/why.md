09 §5.3 `inline_mismatch`: moving non-inline `legacy::v1` into a destination
where `acme::v1` is already declared `inline` (reverse of `shape-inline_ns`) is
refused because the two views disagree on inline-ness.
Pre-image: `dep/acme_inline.h` declares `acme::inline namespace v1`; `a.cpp`
declares non-inline `legacy::v1::S`.
Naive post-image: renaming `legacy` to `acme` compiles, with only a warning, but
makes `legacy::v1::S` reachable as `acme::S`, changing lookup.
Expected refusal: `refuse(inline_mismatch)` at `a.cpp:3:1` pinning `legacy::v1::S`.
