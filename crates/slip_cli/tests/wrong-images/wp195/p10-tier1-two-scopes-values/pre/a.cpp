namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
#define DEF(x) namespace legacy { constexpr int f() { return x; } } constexpr int g() { return x; }
DEF(helper())
constexpr bool zz_check_0 = legacy::f() == 1;
constexpr bool zz_check_1 = g() == 2;
