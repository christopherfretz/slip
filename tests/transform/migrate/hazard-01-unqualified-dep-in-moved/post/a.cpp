#include "dep/dep.h"
namespace acme {
constexpr int f() {
  legacy::Dep d{5};
  return d.v;
}
}
static_assert(acme::f() == 5);
