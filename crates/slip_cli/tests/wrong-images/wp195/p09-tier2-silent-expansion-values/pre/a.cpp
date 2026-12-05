#include "m.h"
namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
namespace legacy { constexpr int f() { return CALL_H; } }
constexpr int k() { return CALL_H; }
constexpr bool zz_check_0 = legacy::f() == 1;
constexpr bool zz_check_1 = k() == 2;
