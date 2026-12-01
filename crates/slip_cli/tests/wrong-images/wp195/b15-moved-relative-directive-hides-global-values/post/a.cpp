#include "dep/a.h"
constexpr int w = 5;
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { constexpr int f() { using namespace sub; return w + legacy::sub::y; } }
constexpr bool zz_check_0 = acme::f() == 11;
