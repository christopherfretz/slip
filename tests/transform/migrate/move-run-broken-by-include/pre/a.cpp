namespace legacy {
constexpr int m1() { return 1; }
constexpr int s1() { return 2; }
#include "inc.h"
constexpr int s2() { return 3; }
constexpr int m2() { return 4; }
}
static_assert(legacy::m1() == 1);
static_assert(legacy::s1() == 2);
static_assert(legacy::inc_m() == 10);
static_assert(legacy::s2() == 3);
static_assert(legacy::m2() == 4);
