namespace acme {
constexpr int m1 = 10;
} namespace legacy {
#include "dep/list.def"
} namespace acme {
constexpr int m2 = 20;
}
static_assert(acme::m1 == 10);
static_assert(legacy::dep_a == 1);
static_assert(legacy::dep_b == 2);
static_assert(acme::m2 == 20);
