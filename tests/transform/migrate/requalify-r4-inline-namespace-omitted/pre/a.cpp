#include "dep/dep.h"
namespace legacy {
constexpr int f() { return dep_k; }
}
static_assert(legacy::f() == 9);
