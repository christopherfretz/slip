#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace acme { template <class T> constexpr int m(T t) { return h(t); } }
constexpr bool zz_check_0 = acme::m(0) == 1;
