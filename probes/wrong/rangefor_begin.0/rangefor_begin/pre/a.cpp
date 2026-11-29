#include "dep/dep.h"
namespace acme {
constexpr const int *begin(const legacy::DepRange &r) { return r.data; }
constexpr const int *end(const legacy::DepRange &r) { return r.data + 2; }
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
