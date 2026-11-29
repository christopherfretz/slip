#include "dep/dep.h"
namespace legacy {
constexpr int g() {
  Dep d{};
  return process(d);
}
}
static_assert(legacy::g() == 1);
