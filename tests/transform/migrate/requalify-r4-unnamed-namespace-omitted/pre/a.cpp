#include "dep/dep.h"
namespace legacy {
constexpr int f() { return dep_u; }
}
static_assert(legacy::f() == 7);
