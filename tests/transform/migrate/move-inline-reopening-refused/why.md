09 §5.3 `inline_reopening`: an owned block reopens `v1` without `inline` while
the first opening of `legacy::v1` is in a read-only file (`dep/inline_ns.h`).
Moving the block into `acme` would make `acme::v1` non-inline, breaking lookup
of `acme::mover()`.
Expected refusal: `refuse(inline_reopening)` at `a.cpp:3:1` pinning
`legacy::v1::mover()`.
