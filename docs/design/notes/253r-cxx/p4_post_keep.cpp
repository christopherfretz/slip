namespace legacy { namespace det { constexpr int f(long) { return 2; } } using namespace det; }
namespace acme { namespace det { constexpr int f(int) { return 1; } } constexpr int k() { return 0; } }
static_assert(legacy::f(1) == 1);   // fails: binds legacy::det::f(long)
