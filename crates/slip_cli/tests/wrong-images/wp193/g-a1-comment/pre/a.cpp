inline namespace acme {}
constexpr int g(long) { return 1; }
namespace // was inline
legacy { constexpr int g(int) { return 2; } }
static_assert(g(0) == 1);
