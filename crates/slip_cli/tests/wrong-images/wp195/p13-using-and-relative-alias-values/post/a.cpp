#include "dep/d.h"
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { namespace sub { constexpr int z = 7; } }
namespace acme {
using dep::Thing;
namespace S = sub;
constexpr int f() { return Thing::v + S::y * 10 + acme::sub::z * 100; }
}
constexpr bool zz_check_0 = acme::f() == 5 + 60 + 700;
