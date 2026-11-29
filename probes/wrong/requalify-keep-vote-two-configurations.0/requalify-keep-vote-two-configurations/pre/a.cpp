#include "dep/dep.h"
namespace acme {
constexpr int g() {
#ifdef LOCAL_X
  constexpr int X = 1;
#endif
  return legacy::X;
}
}
static_assert(acme::g() == 1);
