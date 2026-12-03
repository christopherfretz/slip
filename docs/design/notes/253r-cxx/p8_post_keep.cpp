namespace x { constexpr int f(int) { return 1; } }
constexpr int f(long) { return 2; }
namespace legacy { using namespace x; }
namespace acme { constexpr int u() { return f(1); } }
static_assert(acme::u() == 1);      // fails: ::f(long)
