namespace x { constexpr int f(int) { return 1; } }
namespace legacy { using namespace x; }
namespace acme { constexpr int k() { return 0; } }
static_assert(acme::f(1) == 1);     // ill-formed
