inline namespace acme {}
constexpr int g(long) { return 1; }
namespace // was inline
legacy { constexpr int g(int) { return 2; } }
constexpr bool zz_check_0 = g(0) == 1;
