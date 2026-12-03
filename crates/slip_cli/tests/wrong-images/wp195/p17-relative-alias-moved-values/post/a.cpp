#include "dep/a.h"
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { namespace sub { constexpr int z = 7; } }
namespace acme {
namespace S = sub;
constexpr int f() { return S::y + acme::sub::z * 10; }
}
constexpr bool zz_check_0 = acme::f() == 6 + 70;
