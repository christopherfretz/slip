namespace sub { constexpr int y = 1; }
namespace acme { namespace sub { constexpr int y = 2; } }
namespace acme { namespace S = sub; constexpr int g() { return S::y; } }
constexpr bool zz_check_0 = acme::g() == 1;
