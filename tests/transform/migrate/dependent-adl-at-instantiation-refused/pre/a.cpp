#include "dep/dep.h"
namespace legacy {
template <class T>
constexpr int call(T x) {
  return helper(x);
}
}
static_assert(legacy::call(legacy::Dep{1}) == 1);
static_assert(legacy::call(ext::Ext{2}) == 12);
