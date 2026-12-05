#include "dep/a.h"
constexpr int w = 5;
namespace acme { namespace sub { constexpr int y = 6; } namespace A = ::legacy::sub; }
namespace acme { constexpr int f() { using namespace A; return w + acme::sub::y; } }
static_assert(acme::f() == 11);
