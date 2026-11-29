namespace legacy {
constexpr int m1 = 10;
#include "dep/list.def"
constexpr int m2 = 20;
}
static_assert(legacy::m1 == 10);
static_assert(legacy::dep_a == 1);
static_assert(legacy::dep_b == 2);
static_assert(legacy::m2 == 20);
