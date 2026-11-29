#include "dep/dep.h"
namespace legacy {
template <class T>
constexpr int call(T x) {
  return helper(x);
}
}
