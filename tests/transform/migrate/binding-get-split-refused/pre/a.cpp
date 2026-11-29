#include "dep/dep.h"
namespace legacy {
struct Pair {
  int x;
  int y;
};
}
namespace std {
template <>
struct tuple_size<legacy::Pair> {
  static constexpr size_t value = 2;
};
template <size_t I>
struct tuple_element<I, legacy::Pair> {
  using type = int;
};
}
constexpr int sum() {
  legacy::Pair p{2, 3};
  auto [a, b] = p;
  return a + b;
}
static_assert(sum() == 5);
