// std: c++20
#include "side.h"
// Review of PR #61 (Kiln WP-3709): the namespace function's definition is an
// instantiated friend; a qualified call must see it (clang++-19 accepts).
namespace n {
constexpr int f(int);
template <class T> struct A { friend constexpr int f(int) { return 7; } T x{}; };
}
n::A<int> a;
static_assert(n::f(1) == 7);
