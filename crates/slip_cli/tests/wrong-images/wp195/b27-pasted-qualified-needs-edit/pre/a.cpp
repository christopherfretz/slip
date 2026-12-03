#define CAT(a, b) a##b
namespace legacy { constexpr int mover() { return 1; } }
constexpr int k() { return legacy::CAT(mov, er)(); }
static_assert(k() == 1);
