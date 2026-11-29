#include "dep/dep.h"
namespace acme {
struct Mine {
  int v;
};
constexpr int helper(Mine m) { return m.v + 1; }
}
namespace legacy {
template <class T>
constexpr int call(T x) {
  return legacy::helper(x);
}
}
static_assert(legacy::call(legacy::Dep{2}) == 2);
static_assert(legacy::call(acme::Mine{2}) == 3);
