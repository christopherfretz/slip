#include "dep/macros.h"
namespace legacy {
constexpr int m1() { return 1; }
DEP_DEFINE_GETTER(42)
constexpr int m2() { return 2; }
}
static_assert(legacy::m1() == 1);
static_assert(legacy::dep_val() == 42);
static_assert(legacy::m2() == 2);
