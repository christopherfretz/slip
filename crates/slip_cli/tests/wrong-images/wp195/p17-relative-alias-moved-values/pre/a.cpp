#include "dep/a.h"
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace legacy { namespace sub { constexpr int z = 7; } }
namespace legacy {
namespace S = sub;
constexpr int f() { return S::y + S::z * 10; }
}
constexpr bool zz_check_0 = legacy::f() == 6 + 70;
