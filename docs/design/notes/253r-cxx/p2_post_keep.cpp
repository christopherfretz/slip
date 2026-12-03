namespace z { constexpr int f(int) { return 1; } }
namespace x { using namespace z; }
namespace w { constexpr int f(long) { return 2; } }
namespace legacy { using namespace w; }
namespace acme { using namespace x; constexpr int k() { return 0; } }
static_assert(legacy::f(1) == 1);   // fails: binds w::f(long) == 2
