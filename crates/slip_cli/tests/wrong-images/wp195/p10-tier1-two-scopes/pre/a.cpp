namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
#define DEF(x) namespace legacy { constexpr int f() { return x; } } constexpr int g() { return x; }
DEF(helper())
static_assert(legacy::f() == 1);
static_assert(g() == 2);
