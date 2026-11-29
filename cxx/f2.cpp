#include <cstdio>
struct G {};
inline bool operator==(G, G) { puts("  ::operator==(G,G) (rewritten !=)"); return true; }
namespace legacy { inline bool operator!=(G, G) { puts("  legacy::operator!=(G,G) [dependency]"); return true; } }
namespace adl { struct S {}; inline bool operator!=(S, S) { puts("  adl::operator!=(S,S)"); return false; } }
#ifndef POST
namespace legacy { template <class T> bool ne(T a, T b) { return a != b; } }
#define NS legacy
#else
namespace acme { template <class T> bool ne(T a, T b) { return a != b; } }
#define NS acme
#endif
int main() {
  puts(" in run: ne(adl::S)"); NS::ne(adl::S{}, adl::S{});
  puts(" outside run: ne(G)"); NS::ne(G{}, G{});
}
