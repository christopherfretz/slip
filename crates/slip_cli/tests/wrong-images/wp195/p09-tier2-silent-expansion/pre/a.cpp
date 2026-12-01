#include "m.h"
namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
namespace legacy { constexpr int f() { return CALL_H; } }
constexpr int k() { return CALL_H; }
static_assert(legacy::f() == 1);
static_assert(k() == 2);
