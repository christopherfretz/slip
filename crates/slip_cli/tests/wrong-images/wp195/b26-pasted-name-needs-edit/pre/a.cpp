#define CAT(a, b) a##b
namespace legacy { constexpr int helper() { return 1; } }
constexpr int helper() { return 2; }
namespace legacy { constexpr int f() { return CAT(hel, per)(); } }
static_assert(legacy::f() == 1);
