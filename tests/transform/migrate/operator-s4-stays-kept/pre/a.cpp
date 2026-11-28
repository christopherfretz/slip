#include "dep/dep.h"
namespace legacy {
constexpr int operator+(Dep a, Dep b) { return a.v + b.v; }
constexpr int caller() {
  Dep a{2};
  Dep b{3};
  return a + b;
}
}
static_assert(legacy::caller() == 5);
