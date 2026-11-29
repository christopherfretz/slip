#include "dep/range.h"
namespace legacy {
constexpr const int *begin(const DepRange &r) { return r.a; }
constexpr const int *end(const DepRange &r) { return r.a + 2; }
} namespace acme {
constexpr int sum(const legacy::DepRange &r) {
  int s = 0;
  for (int x : r) s += x;
  return s;
}
}
constexpr legacy::DepRange kRange{{3, 4}};
static_assert(acme::sum(kRange) == 7);
