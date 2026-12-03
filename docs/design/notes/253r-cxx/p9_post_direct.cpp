namespace x { constexpr int f(int) { return 1; } }
constexpr int f(long) { return 2; }
namespace acme { using namespace x; constexpr int k() { return 0; } }
namespace legacy { constexpr int u() { return x::f(1); } }
static_assert(legacy::u() == 1);
