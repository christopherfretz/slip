#include "dep/dep.h"
namespace legacy {
constexpr int fn(Dep d) { return d.v + 1; }
}
namespace legacy {
constexpr int caller() {
  Dep d{4};
  return fn(d);
}
}
static_assert(legacy::caller() == 5);
