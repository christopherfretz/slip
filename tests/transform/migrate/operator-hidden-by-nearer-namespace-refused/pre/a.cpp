#include "dep/dep.h"
namespace legacy {
template <class T>
constexpr bool same(T a, T b) {
  return a == b;
}
}
static_assert(legacy::same(N::P{1}, N::P{1}));
