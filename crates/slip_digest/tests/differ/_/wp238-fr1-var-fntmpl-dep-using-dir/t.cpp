// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent FunctionTemplate friend with `using namespace acme;`,
// unqualified `h2(U, T)` vs `::acme::h2(U, T)`.
// clang++-19: unqualified ignores using-directive and declares `legacy::h2`,
// qualified befriends `acme::h2` -> must differ.
namespace acme { template <class U> int h2(U, long); template <class U> int h2(U, double); }
namespace legacy {
using namespace acme;
template <class T> struct S {
#ifdef B
  template <class U> friend int ::acme::h2(U, T);
#else
  template <class U> friend int h2(U, T);
#endif
};
}
