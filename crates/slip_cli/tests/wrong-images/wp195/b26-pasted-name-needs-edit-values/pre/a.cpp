#define CAT(a, b) a##b
namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
namespace legacy { constexpr int f() { return CAT(hel, per)(); } }
constexpr bool zz_check_0 = legacy::f() == 1;
