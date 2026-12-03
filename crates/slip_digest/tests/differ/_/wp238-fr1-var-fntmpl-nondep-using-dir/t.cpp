// std: c++20
#include "side.h"
// WP-238 FR1 variant: non-dependent FunctionTemplate friend with `using namespace acme;`,
// unqualified `h2(U)` vs `::acme::h2(U)`.
// clang++-19: unqualified ignores using-directive and declares `legacy::h2`,
// qualified befriends `acme::h2` -> must differ.
namespace acme { template <class U> int h2(U); }
namespace legacy {
using namespace acme;
struct C {
#ifdef B
  template <class U> friend int ::acme::h2(U);
#else
  template <class U> friend int h2(U);
#endif
};
}
