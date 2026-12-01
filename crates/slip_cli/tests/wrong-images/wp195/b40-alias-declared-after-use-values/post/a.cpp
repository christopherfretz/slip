#include "dep/a.h"
namespace sub { constexpr int y = 99; }
namespace acme { namespace det { constexpr int y = 6; } }
namespace acme { constexpr int f() { return sub::y; } }
namespace acme { namespace sub = det; }
constexpr bool zz_check_0 = acme::f() == 99;
