#define CAT(a, b) a##b
namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
namespace acme { constexpr int f() { return CAT(hel, per)(); } }
constexpr bool zz_check_0 = acme::f() == 1;
