#include "dep/a.h"
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace legacy { struct C { static constexpr int m() { using sub::y; return y; } }; }
constexpr bool zz_check_0 = legacy::C::m() == 6;
