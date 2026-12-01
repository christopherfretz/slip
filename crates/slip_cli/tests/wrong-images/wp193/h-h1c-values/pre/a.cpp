#include "dep/o.h"
#define inline
namespace a::inline legacy { constexpr int g(int) { return 2; } }
#undef inline
namespace a { constexpr int g(long) { return 1; } constexpr bool zz_check_0 = g(0) == 2; }
