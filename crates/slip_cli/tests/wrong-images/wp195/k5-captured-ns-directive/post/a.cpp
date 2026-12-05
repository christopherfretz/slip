namespace sub { constexpr int y = 1; }
namespace acme { namespace sub { constexpr int y = 2; } }
namespace acme { using namespace sub; }
namespace acme { constexpr int g() { return y; } }
static_assert(acme::g() == 1);
