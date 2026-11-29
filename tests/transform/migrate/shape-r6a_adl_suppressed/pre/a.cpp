#include "dep/cpo.h"
namespace legacy {
constexpr int g() {
  Dep d;
  return f(d);
}
static_assert(g() == 1);
}
