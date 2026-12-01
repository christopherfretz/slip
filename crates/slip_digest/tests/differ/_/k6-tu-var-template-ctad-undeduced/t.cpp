#include "side.h"
// std: c++20
// WP-218 fix round 1, review SF-1 (ledger row 93), the test for after the
// Kiln fix: side B adds a deduction guide that changes what `vt2<int>`
// deduces, so clang 19 types `use` as `H2<int> *` on side A and
// `H2<long> *` on side B (`-DPROOF` and `-DB -DPROOF` pass). Kiln types the
// reference `vt2<int>` with the bare placeholder `H2` on both sides, so
// without the row-93 refusal `use` is called unchanged; with it the TU is
// indeterminate (`indeterminate/_/k6-tu-var-template-ctad-undeduced`).
// Pending until Kiln types the reference.
template <class T> struct H2 { H2(T) {} };
#ifdef B
H2(int) -> H2<long>;
#endif
template <class T> inline H2 vt2 = T{};
auto *use = &vt2<int>;
#ifdef PROOF
#ifndef B
static_assert(__is_same(decltype(vt2<int>), H2<int>));
#else
static_assert(__is_same(decltype(vt2<int>), H2<long>));
#endif
#endif
