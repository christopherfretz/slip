#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
};
template <class T>
constexpr int hook(const T &x) {
  return x.v + 1;
}
}
static_assert(dep::call(legacy::Dep{6}) == 7);
static_assert(dep::call(legacy::Mine{8}) == 9);
