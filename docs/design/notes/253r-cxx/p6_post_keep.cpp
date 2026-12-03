namespace y { constexpr int f(long) { return 2; } }
namespace legacy { using namespace y; }
namespace acme { constexpr int f(int) { return 1; } }
static_assert(legacy::f(1) == 1);   // fails: y::f(long)
