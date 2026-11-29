#include "dep/macros.h"
namespace acme {
constexpr int m1() { return 1; }
} namespace legacy {
DEP_DEFINE_GETTER(42)
} namespace acme {
constexpr int m2() { return 2; }
}
static_assert(acme::m1() == 1);
static_assert(legacy::dep_val() == 42);
static_assert(acme::m2() == 2);
