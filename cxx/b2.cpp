#include <cstdio>
namespace adl { struct B {}; struct D : B {}; inline int f(B) { puts("  adl::f(B)"); return 1; } }
namespace acme { inline int f(adl::D) { puts("  acme::f(adl::D) [destination, existing]"); return 2; } }
#ifndef POST
namespace legacy { template <class T> int g(T t) { return f(t); } }
#define NS legacy
#else
namespace acme { template <class T> int g(T t) { return f(t); } }
#define NS acme
#endif
int main() {
  puts(" in run: g(adl::B)"); NS::g(adl::B{});
  puts(" outside run: g(adl::D)"); NS::g(adl::D{});
}
