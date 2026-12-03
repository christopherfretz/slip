constexpr int operator""_x(unsigned long long) { return 2; }
namespace legacy { constexpr int operator""_x(unsigned long long) { return 1; } }
namespace legacy { constexpr int f() { return 5_x; } }
constexpr bool zz_check_0 = legacy::f() == 1;
