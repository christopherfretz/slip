#include "dep/cpo.h"
namespace acme {
constexpr int g() {
  legacy::Dep d;
  return legacy::f(d);
}
static_assert(g() == 1);
}
