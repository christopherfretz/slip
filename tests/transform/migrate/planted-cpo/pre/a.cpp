#include "dep/planted.h"
namespace legacy {
constexpr int g() {
  Dep d{1};
  return cpo_fn(d);
}
}
static_assert(legacy::g() == 1);
