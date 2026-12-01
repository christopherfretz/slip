#include "m.h"
namespace legacy { constexpr int helper() { return 1; } }
#include "dep/r.h"
namespace legacy { constexpr int f() { return CALL_H; } }
static_assert(legacy::f() == 1);
static_assert(other::g() == 3);
