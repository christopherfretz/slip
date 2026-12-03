#define GETX acme::x
namespace acme { constexpr int x = 1; }
namespace legacy { constexpr int s() { return GETX; } }
constexpr int f() { int x = 2; return GETX; }
static_assert(legacy::s() == 1);
static_assert(f() == 2);
