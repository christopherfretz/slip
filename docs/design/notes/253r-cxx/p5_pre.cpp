namespace x { constexpr int f(int) { return 1; } }
namespace legacy { using namespace x; }                       // dependency, stays
namespace legacy { constexpr int k() { return 0; } }          // owned, moves
static_assert(legacy::f(1) == 1);
