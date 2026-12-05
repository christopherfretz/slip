#define GET(p) p acme::x
constexpr int x = 3;
namespace acme { constexpr int x = 1; }
namespace legacy { constexpr int s() { return GET(); } }
constexpr int g() { return GET(::); }
static_assert(legacy::s() == 1);
static_assert(g() == 3);
