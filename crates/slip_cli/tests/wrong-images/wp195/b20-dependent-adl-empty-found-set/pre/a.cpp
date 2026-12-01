#include "dep/a.h"
namespace legacy { struct K { int v = 1; }; }
namespace legacy {
template <class T> constexpr int call(T t) { return helper(t); }
constexpr int helper(K k) { return k.v; }
}
static_assert(legacy::call(legacy::K{}) == 1);
