namespace legacy { namespace det { constexpr int f(long) { return 2; } } using namespace det; }
namespace acme { namespace det { constexpr int f(int) { return 1; } } constexpr int k() { return 0; } }
static_assert(acme::det::f(1) == 1);
