// In place is one placement; "pasted anywhere in an opening of the destination" is many.
namespace acme { constexpr int f(long) { return 2; } }                 // resident, before
namespace legacy { constexpr int k() { return acme::f(1); } }          // M
namespace acme { constexpr int f(int) { return 1; } }                  // resident, after
static_assert(legacy::k() == 2);
int main() {}
