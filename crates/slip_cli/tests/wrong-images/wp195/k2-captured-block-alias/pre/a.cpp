namespace sub { constexpr int y = 1; }
namespace legacy { namespace sub { constexpr int y = 2; } }
namespace acme { constexpr int g() { namespace S = sub; return S::y; } }
static_assert(acme::g() == 1);
