namespace x { constexpr int f(int) { return 1; } }
constexpr int f(long) { return 2; }
namespace legacy { using namespace x; }                        // dependency, stays
namespace legacy { constexpr int u() { return f(1); } }        // owned, moves
static_assert(legacy::u() == 1);
