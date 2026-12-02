#define GET(p) p acme::x
constexpr int x = 3;
namespace acme { constexpr int x = 1; }
namespace legacy { constexpr int s() { return GET(); } }
constexpr int g() { return GET(::); }
constexpr bool zz_check_0 = legacy::s() == 1;
constexpr bool zz_check_1 = g() == 3;
