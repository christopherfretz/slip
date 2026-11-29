#include <cstdio>
template <class T, unsigned long N> T* begin(T (&a)[N]) { puts("  ::begin(T(&)[N])"); return a; }
namespace acme { template <class T> T* begin(T& x) { puts("  acme::begin(T&) [destination]"); return &x; } }
namespace adl { struct S {}; inline int* begin(S&) { puts("  adl::begin(S&)"); return nullptr; } }
#ifndef POST
namespace legacy { template <class T> auto bg(T& c) { return begin(c); } }
#define NS legacy
#else
namespace acme { template <class T> auto bg(T& c) { return begin(c); } }
#define NS acme
#endif
int arr[3]; adl::S s;
int main() {
  puts(" in run: bg(adl::S)"); NS::bg(s);
  puts(" outside run: bg(int[3])"); NS::bg(arr);
}
