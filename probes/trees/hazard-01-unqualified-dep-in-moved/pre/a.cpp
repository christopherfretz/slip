#include "dep/dep.h"
namespace legacy {
constexpr int f() {
  Dep d{5};
  return d.v;
}
}
static_assert(legacy::f() == 5);
