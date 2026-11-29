#include "dep/dep.h"
namespace legacy {
template <class T>
constexpr T twice(T a) {
  return a + a;
}
}
