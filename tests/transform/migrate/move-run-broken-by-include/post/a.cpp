namespace acme {
constexpr int m1() { return 1; }
} namespace legacy {
constexpr int s1() { return 2; }
} namespace acme {
#include "inc.h"
} namespace legacy {
constexpr int s2() { return 3; }
} namespace acme {
constexpr int m2() { return 4; }
}
static_assert(acme::m1() == 1);
static_assert(legacy::s1() == 2);
static_assert(acme::inc_m() == 10);
static_assert(legacy::s2() == 3);
static_assert(acme::m2() == 4);
