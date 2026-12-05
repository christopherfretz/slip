namespace sub { constexpr int y = 1; }
namespace legacy { namespace sub { constexpr int y = 2; } }
namespace acme { constexpr int g() { using namespace sub; return y; } }
static_assert(acme::g() == 1);
