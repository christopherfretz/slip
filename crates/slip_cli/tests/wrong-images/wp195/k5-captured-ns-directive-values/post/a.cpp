namespace sub { constexpr int y = 1; }
namespace acme { namespace sub { constexpr int y = 2; } }
namespace acme { using namespace sub; }
namespace acme { constexpr int g() { return y; } }
constexpr bool zz_check_0 = acme::g() == 1;
