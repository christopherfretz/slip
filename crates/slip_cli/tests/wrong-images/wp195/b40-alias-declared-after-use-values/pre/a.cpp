#include "dep/a.h"
namespace sub { constexpr int y = 99; }
namespace legacy { namespace det { constexpr int y = 6; } }
namespace legacy { constexpr int f() { return sub::y; } }
namespace legacy { namespace sub = det; }
constexpr bool zz_check_0 = legacy::f() == 99;
