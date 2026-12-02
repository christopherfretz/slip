namespace other { struct Q {}; }
namespace acme { constexpr int f(other::Q, int) { return 9; } }
namespace acme { constexpr int f(other::Q, long) { return 2; } }
constexpr int u = ::acme::f(other::Q{}, 1);                             // respelled by referent: compiles
static_assert(u == 2);                                                  // fails: u == 9
int main() {}
