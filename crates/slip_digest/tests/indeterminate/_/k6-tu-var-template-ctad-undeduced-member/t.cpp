#include "side.h"
// std: c++20
// WP-218 fix round 1, review SF-1 (ledger row 54): the static data member
// template form of `indeterminate/_/k6-tu-var-template-ctad-undeduced`
// (`.build/review-218/clang/ksm3.cpp`); clang 19 types `SM::vt2<int>` as
// `H2<int>`, Kiln as the bare placeholder `H2`. The digest refuses the
// whole TU (cause `kiln/var-template-ctad-undeduced`).
template <class T> struct H2 { H2(T) {} };
struct SM { template <class T> static inline H2 vt2 = T{}; };
auto *use = &SM::vt2<int>;
#ifdef PROOF
static_assert(__is_same(decltype(SM::vt2<int>), H2<int>));
#endif
