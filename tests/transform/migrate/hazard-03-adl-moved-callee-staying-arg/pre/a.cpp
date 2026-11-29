#include "dep/dep.h"
namespace legacy {
constexpr int op(Dep d) { return d.v + 2; }
}
namespace legacy {
constexpr int caller() {
  Dep d{3};
  return op(d);
}
}
static_assert(legacy::caller() == 5);
