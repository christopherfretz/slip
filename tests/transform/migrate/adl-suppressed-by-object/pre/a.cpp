#include "dep/dep.h"
namespace legacy {
constexpr int g() {
  Dep d{};
  return tag(d);
}
}
static_assert(legacy::g() == 1);
