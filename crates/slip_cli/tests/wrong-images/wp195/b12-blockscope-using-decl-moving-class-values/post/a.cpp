#include "dep/a.h"
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { struct C { static constexpr int m() { using sub::y; return y; } }; }
constexpr bool zz_check_0 = acme::C::m() == 6;
