#include "dep/dep.h"
namespace acme {
namespace sub {
constexpr int f() { return legacy::sub::dep; }
}
}
static_assert(acme::sub::f() == 4);
