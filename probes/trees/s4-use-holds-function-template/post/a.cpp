#include "dep/dep.h"
namespace legacy {
template <class T>
constexpr int hook(const T &x) {
  return x.v + 1;
}
} namespace acme {
constexpr int other() { return 5; }
}
static_assert(dep::call(legacy::Dep{6}) == 7);
static_assert(acme::other() == 5);
