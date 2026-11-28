#include "dep/dep.h"
namespace legacy {
constexpr int operator+(Dep a, Dep b) { return a.v + b.v; }
} namespace acme {
constexpr int caller() {
  legacy::Dep a{2};
  legacy::Dep b{3};
  return a + b;
}
}
static_assert(acme::caller() == 5);
