#include "dep/dep.h"
namespace acme {
template <class T>
constexpr bool same(T a, T b) {
  return a == b;
}
}
static_assert(acme::same(N::P{1}, N::P{1}));
