#include "dep/dep.h"
namespace legacy {
constexpr int g() {
#ifdef LOCAL_X
  constexpr int X = 1;
#endif
  return X;
}
}
static_assert(legacy::g() == 1);
