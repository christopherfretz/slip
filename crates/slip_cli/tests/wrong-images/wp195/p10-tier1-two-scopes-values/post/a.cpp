namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
#define DEF(x) namespace acme { constexpr int f() { return x; } } constexpr int g() { return x; }
DEF(legacy::helper())
constexpr bool zz_check_0 = acme::f() == 1;
constexpr bool zz_check_1 = g() == 2;
