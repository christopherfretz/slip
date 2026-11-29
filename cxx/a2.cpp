#include <cstdio>
// dep.h (read-only): a dependency's member of the old root, and a global overload
namespace legacy { inline int f(int) { puts("  legacy::f(int) [dependency]"); return 1; } }
inline int f(long) { puts("  ::f(long)"); return 2; }
namespace adl { struct S {}; inline int f(S) { puts("  adl::f(S)"); return 3; } }
#ifndef POST
namespace legacy { template <class T> int g(T t) { return f(t); } }
#define NS legacy
#else
namespace acme { template <class T> int g(T t) { return f(t); } }
#define NS acme
#endif
int main() {
  puts(" in run: g(adl::S)"); NS::g(adl::S{});
  puts(" outside run: g(1)"); NS::g(1);
}
