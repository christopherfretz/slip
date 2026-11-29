#include "dep/dep.h"
namespace acme {
struct Pair {
  int x;
  int y;
};
}
namespace std {
template <>
struct tuple_size<acme::Pair> {
  static constexpr size_t value = 2;
};
template <size_t I>
struct tuple_element<I, acme::Pair> {
  using type = int;
};
}
constexpr int sum() {
  acme::Pair p{2, 3};
  auto [a, b] = p;
  return a + b;
}
static_assert(sum() == 5);
