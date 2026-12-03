// std: c++20
#include "side.h"
// WP-238 FR1 variant: non-dependent Function friend with `using namespace acme;`,
// unqualified `h(acme::X)` vs `::acme::h(acme::X)`.
// clang++-19: unqualified ignores using-directive and declares `legacy::h`,
// whereas `::acme::h` befriends `acme::h` -> must differ.
namespace acme { struct X {}; int h(X); }
namespace legacy {
using namespace acme;
struct C {
#ifdef B
  friend int ::acme::h(acme::X);
#else
  friend int h(acme::X);
#endif
};
}
