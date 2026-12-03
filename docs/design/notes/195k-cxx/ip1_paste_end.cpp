namespace acme { constexpr int f(long) { return 2; } }
namespace acme { constexpr int f(int) { return 1; }
constexpr int k() { return acme::f(1); } }                             // pasted at the end of the last opening
static_assert(acme::k() == 2);                                          // fails: k() == 1
int main() {}
