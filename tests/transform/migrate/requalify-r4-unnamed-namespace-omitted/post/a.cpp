#include "dep/dep.h"
namespace acme {
constexpr int f() { return legacy::dep_u; }
}
static_assert(acme::f() == 7);
