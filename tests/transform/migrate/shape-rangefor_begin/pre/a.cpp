#include "dep/range.h"
namespace legacy {
constexpr const int *begin(const DepRange &r) { return r.a; }
constexpr const int *end(const DepRange &r) { return r.a + 2; }
constexpr int sum(const DepRange &r) {
  int s = 0;
  for (int x : r) s += x;
  return s;
}
}
constexpr legacy::DepRange kRange{{3, 4}};
static_assert(legacy::sum(kRange) == 7);
