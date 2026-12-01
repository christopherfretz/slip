#include "side.h"
// std: c++20
// WP-218 fix round 1, review SF-1 (ledger row 54): Kiln deduces the class
// template argument deduction placeholder of the variable template
// specialization `vt2<int>` (`H2<int>`), but types the reference
// `vt2<int>` with the bare placeholder `H2`, where clang 19 has `H2<int>`
// (`.build/review-218/clang/vt.cpp`). `use` would then have the same type
// on both sides of `differ/_/k6-tu-var-template-ctad-undeduced`, where
// clang's differs. The digest refuses the whole TU
// (`walk::refuse_var_ctad_tu`, cause `kiln/var-template-ctad-undeduced`)
// until Kiln types the reference; `sizeof(vt2<int>)` errors in Kiln
// ("incomplete type 'H2'"), which also fails closed.
template <class T> struct H2 { H2(T) {} };
template <class T> inline H2 vt2 = T{};
auto *use = &vt2<int>;
#ifdef PROOF
static_assert(__is_same(decltype(vt2<int>), H2<int>));
#endif
