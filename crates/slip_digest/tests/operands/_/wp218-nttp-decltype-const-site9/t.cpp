#include "side.h"
// WP-218: Kiln WP-3799 drops a non-type template parameter's top-level cv
// ([temp.param]/6, `adjust_nttp_type`), as clang does, and the `decltype`
// sugar of a `const` type goes with it. `decltype(K)` of a `constexpr` K is
// stored as `int`: no `decltype` is left for site 1 and K is a site-9 entry
// of `X`'s operand unit. `decltype(J)` of a non-const J keeps its sugar: J is
// site 1 of `Y`'s. Either way the name is written once.
constexpr int K = 2;
int J = 2;
template<decltype(K) p> struct X;
template<decltype(J) p> struct Y;
