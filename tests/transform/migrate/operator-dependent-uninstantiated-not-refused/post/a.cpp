#include "dep/dep.h"
namespace acme {
template <class T>
constexpr T twice(T a) {
  return a + a;
}
}
