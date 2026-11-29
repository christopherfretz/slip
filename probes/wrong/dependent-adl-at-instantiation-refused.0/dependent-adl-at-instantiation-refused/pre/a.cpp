#include "dep/dep.h"
namespace acme {
template <class T>
constexpr int call(T x) {
  return legacy::helper(x);
}
}
static_assert(acme::call(legacy::Dep{1}) == 1);
static_assert(acme::call(ext::Ext{2}) == 12);
