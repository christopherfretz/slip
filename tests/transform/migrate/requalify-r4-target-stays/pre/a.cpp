#include "dep/dep.h"
namespace legacy {
namespace sub {
constexpr int f() { return dep; }
}
}
static_assert(legacy::sub::f() == 4);
