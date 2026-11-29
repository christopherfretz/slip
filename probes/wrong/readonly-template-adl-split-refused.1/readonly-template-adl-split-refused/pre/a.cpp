#include "dep/dep.h"
namespace acme {
struct Mine {
  int v;
};
} namespace legacy {
template <class T>
constexpr int hook(const T &x) {
  return x.v + 1;
}
}
static_assert(dep::call(legacy::Dep{6}) == 7);
static_assert(dep::call(acme::Mine{8}) == 9);
