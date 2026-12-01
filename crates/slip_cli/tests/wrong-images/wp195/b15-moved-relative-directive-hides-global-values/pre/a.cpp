#include "dep/a.h"
constexpr int w = 5;
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace legacy { constexpr int f() { using namespace sub; return w + y; } }
constexpr bool zz_check_0 = legacy::f() == 11;
