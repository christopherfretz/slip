#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
};
constexpr int helper(Mine m) { return m.v + 1; }
}
namespace legacy {
template <class T>
constexpr int call(T x) {
  return helper(x);
}
}
static_assert(legacy::call(legacy::Dep{2}) == 2);
static_assert(legacy::call(legacy::Mine{2}) == 3);
