09 §5.3 `linkage_block`: a stayer inside an `extern "C" { ... }` block that also
holds movers inside the namespace cannot be wrapped by closing only the
namespace.
Pre-image: `extern "C" { c_stayer(); c_mover(); }` plus `outside_mover()` inside
`namespace legacy`, with `c_stayer` pinned by S3.
Expected refusal: `refuse(linkage_block)` at `a.cpp:2:1` pinning only the movers
in the linkage block (`legacy::c_mover()`, not `legacy::outside_mover()`).
