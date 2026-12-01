constexpr int operator""_x(unsigned long long) { return 2; }
namespace legacy { constexpr int operator""_x(unsigned long long) { return 1; } }
namespace acme { constexpr int f() { return 5_x; } }
static_assert(acme::f() == 1);
