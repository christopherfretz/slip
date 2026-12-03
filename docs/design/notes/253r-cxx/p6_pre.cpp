namespace y { constexpr int f(long) { return 2; } }
namespace legacy { using namespace y; }                       // dependency, stays
namespace legacy { constexpr int f(int) { return 1; } }       // owned, moves
static_assert(legacy::f(1) == 1);
