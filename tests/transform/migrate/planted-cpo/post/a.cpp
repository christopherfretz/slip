#include "dep/planted.h"
namespace acme {
constexpr int g() {
  legacy::Dep d{1};
  return legacy::cpo_fn(d);
}
}
static_assert(acme::g() == 1);
