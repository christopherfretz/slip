#include "dep/dep.h"
namespace acme {
template <class T>
constexpr int call(T x) {
  return legacy::helper(x);
}
}
