#include "dep/dep.h"
namespace legacy {
constexpr const int *begin(const DepRange &r) { return r.data; }
constexpr const int *end(const DepRange &r) { return r.data + 2; }
} namespace acme {
constexpr int sum() {
  legacy::DepRange r{{2, 3}};
  int s = 0;
  for (int x : r) {
    s += x;
  }
  return s;
}
}
static_assert(acme::sum() == 5);
