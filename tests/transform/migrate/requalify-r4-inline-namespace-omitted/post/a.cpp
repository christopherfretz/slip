#include "dep/dep.h"
namespace acme {
constexpr int f() { return legacy::dep_k; }
}
static_assert(acme::f() == 9);
