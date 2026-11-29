#include "dep/dep.h"
namespace acme {
constexpr int operator+(legacy::Dep a, legacy::Dep b) { return a.v + b.v; }
constexpr int caller() {
  legacy::Dep a{2};
  legacy::Dep b{3};
  return a + b;
}
}
static_assert(acme::caller() == 5);
static_assert(legacy::Dep{1} + legacy::Dep{2} == 3);
