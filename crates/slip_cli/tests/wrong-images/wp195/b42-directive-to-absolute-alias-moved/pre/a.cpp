#include "dep/a.h"
constexpr int w = 5;
namespace legacy { namespace sub { constexpr int y = 6; } namespace A = ::legacy::sub; }
namespace legacy { constexpr int f() { using namespace A; return w + y; } }
static_assert(legacy::f() == 11);
