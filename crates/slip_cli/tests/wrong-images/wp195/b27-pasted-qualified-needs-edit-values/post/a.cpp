#define CAT(a, b) a##b
namespace acme { constexpr int mover() { return 1; } }
constexpr int k() { return legacy::CAT(mov, er)(); }
constexpr bool zz_check_0 = k() == 1;
