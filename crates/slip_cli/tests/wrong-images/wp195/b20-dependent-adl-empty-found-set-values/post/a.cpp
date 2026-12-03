#include "dep/a.h"
namespace acme { struct K { int v = 1; }; }
namespace legacy {
template <class T> constexpr int call(T t) { return helper(t); }
constexpr int helper(acme::K k) { return k.v; }
}
constexpr bool zz_check_0 = legacy::call(acme::K{}) == 1;
