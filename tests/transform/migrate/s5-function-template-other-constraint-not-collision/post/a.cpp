#include "dep/dep.h"
namespace acme {
struct Tagged {
  int v;
};
template <class T>
  requires requires(const T &x) { x.v; }
constexpr int pick(const T &x) {
  return x.v;
}
}
static_assert(acme::pick(acme::Tagged{7}) == 7);
static_assert(acme::pick(0) == 100);
