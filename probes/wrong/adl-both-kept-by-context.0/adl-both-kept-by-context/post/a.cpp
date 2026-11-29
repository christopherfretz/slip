#include "dep/dep.h"
namespace acme {
constexpr int fn(legacy::Dep d) { return d.v + 1; }
constexpr int caller() {
  legacy::Dep d{4};
  return legacy::fn(d);
}
}
static_assert(acme::caller() == 5);
