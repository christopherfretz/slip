#include "dep/dep.h"
namespace acme {
constexpr int op(legacy::Dep d) { return d.v + 2; }
}
namespace legacy {
constexpr int caller() {
  Dep d{3};
  return acme::op(d);
}
}
static_assert(legacy::caller() == 5);
