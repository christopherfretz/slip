#include "dep/a.h"
constexpr int w = 5;
namespace acme { namespace sub { constexpr int y = 6; } namespace A = ::legacy::sub; }
namespace acme { constexpr int f() { using namespace A; return w + acme::sub::y; } }
constexpr bool zz_check_0 = acme::f() == 11;
