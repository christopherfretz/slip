#define GETX acme::x
namespace acme { constexpr int x = 1; }
namespace legacy { constexpr int s() { return GETX; } }
constexpr int f() { int x = 2; return GETX; }
constexpr bool zz_check_0 = legacy::s() == 1;
constexpr bool zz_check_1 = f() == 2;
