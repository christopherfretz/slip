#include "dep/dep.h"
namespace acme {
struct Mine {
  int v;
};
template <class T>
constexpr int call(T x) {
  return legacy::helper(x);
}
}
static_assert(acme::call(acme::Mine{5}) == 5);
