namespace legacy { namespace det { constexpr int f(long) { return 2; } } using namespace det; } // dependency, stays
namespace legacy { namespace det { constexpr int f(int) { return 1; } } constexpr int k() { return 0; } } // owned, moves
static_assert(legacy::f(1) == 1);
