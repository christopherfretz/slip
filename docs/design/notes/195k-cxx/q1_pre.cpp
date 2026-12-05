// A rooted qualifier fixes where lookup happens, not who wins there (09 s01; V11 by name).
namespace other { struct Q {}; }
namespace acme { constexpr int f(other::Q, int) { return 9; } }        // resident
namespace legacy { constexpr int f(other::Q, long) { return 2; } }     // M
constexpr int u = legacy::f(other::Q{}, 1);                             // owned, outside the root
static_assert(u == 2);
int main() {}
