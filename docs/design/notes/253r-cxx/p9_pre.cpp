namespace x { constexpr int f(int) { return 1; } }
constexpr int f(long) { return 2; }
namespace legacy { using namespace x; constexpr int k() { return 0; } }  // owned, moves
namespace legacy { constexpr int u() { return f(1); } }                  // stays (held)
static_assert(legacy::u() == 1);
