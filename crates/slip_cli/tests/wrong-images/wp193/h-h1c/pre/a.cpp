#include "dep/o.h"
#define inline
namespace a::inline legacy { constexpr int g(int) { return 2; } }
#undef inline
namespace a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }
