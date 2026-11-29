#include "dep/dep.h"
namespace acme {
constexpr int fn(legacy::Dep d) { return d.v + 1; }
}
namespace legacy {
constexpr int caller() {
  Dep d{4};
  return acme::fn(d);
}
}
static_assert(legacy::caller() == 5);
