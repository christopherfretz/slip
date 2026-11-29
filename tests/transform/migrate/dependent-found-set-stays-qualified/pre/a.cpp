#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
};
template <class T>
constexpr int call(T x) {
  return helper(x);
}
}
static_assert(legacy::call(legacy::Mine{5}) == 5);
