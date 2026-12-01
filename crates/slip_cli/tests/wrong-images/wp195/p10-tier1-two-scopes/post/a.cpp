namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
#define DEF(x) namespace acme { constexpr int f() { return x; } } constexpr int g() { return x; }
DEF(legacy::helper())
static_assert(acme::f() == 1);
static_assert(g() == 2);
