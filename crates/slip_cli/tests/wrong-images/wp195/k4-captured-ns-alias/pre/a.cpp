namespace sub { constexpr int y = 1; }
namespace legacy { namespace sub { constexpr int y = 2; } }
namespace acme { namespace S = sub; constexpr int g() { return S::y; } }
static_assert(acme::g() == 1);
