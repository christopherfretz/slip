namespace acme { constexpr int f(long) { return 2; } }
namespace acme { constexpr int k() { return acme::f(1); } }            // the opening renamed where it stands
namespace acme { constexpr int f(int) { return 1; } }
static_assert(acme::k() == 2);
int main() {}
