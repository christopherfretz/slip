#include "m.h"
namespace legacy { constexpr int helper() { return 1; } }
#include "dep/r.h"
namespace acme { constexpr int f() { return CALL_H; } }
constexpr bool zz_check_0 = acme::f() == 1;
constexpr bool zz_check_1 = other::g() == 3;
