namespace sub { constexpr int y = 1; }
namespace legacy { namespace sub { constexpr int y = 2; } }
namespace acme { constexpr int g() { namespace S = sub; return S::y; } }
constexpr bool zz_check_0 = acme::g() == 1;
