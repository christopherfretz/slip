#include "dep/dep.h"
namespace acme {
constexpr int g() {
  legacy::Dep d{};
  return legacy::process(d);
}
}
static_assert(acme::g() == 1);
