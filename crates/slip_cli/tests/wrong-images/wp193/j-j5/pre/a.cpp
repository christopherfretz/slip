namespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }
#include "dep/m.h"
namespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }
