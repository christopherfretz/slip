#include "dep/a.h"
constexpr int w = 5;
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { constexpr int f() { using namespace sub; return w + legacy::sub::y; } }
static_assert(acme::f() == 11);
