#include "dep/dep.h"
namespace acme {
template <std::size_t I>
constexpr int get(const legacy::DepPair &p) {
  if constexpr (I == 0) {
    return p.x;
  } else {
    return p.y;
  }
}
constexpr int sum() {
  legacy::DepPair p{2, 3};
  auto [a, b] = p;
  return a + b;
}
}
static_assert(acme::sum() == 5);
