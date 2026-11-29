#include <cstdio>
namespace legacy { inline int f(int) { puts("  legacy::f(int) [dependency]"); return 1; } }
inline int f(long) { puts("  ::f(long)"); return 2; }
namespace adl { struct S { friend int f(S) { puts("  adl::S hidden friend f"); return 3; } }; }
#ifndef POST
namespace legacy { template <class T> int g(T t) { return f(t); } }
#define NS legacy
#else
namespace acme { template <class T> int g(T t) { return f(t); } }
#define NS acme
#endif
int main() {
  puts(" in run: g(adl::S)"); NS::g(adl::S{});
  puts(" outside run: g('c')"); NS::g('c');
}
