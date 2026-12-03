// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent Function friend with `using namespace acme;`,
// unqualified `h(T)` vs `::acme::h(T)`.
// clang++-19: unqualified friend ignores using-directive and declares `legacy::h(T)`,
// whereas `::acme::h(T)` befriends `acme::h(T)` -> must differ.
namespace acme { int h(long); int h(double); }
namespace legacy {
using namespace acme;
template <class T> struct S {
#ifdef B
  friend int ::acme::h(T);
#else
  friend int h(T);
#endif
};
}
