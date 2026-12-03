// std: c++20
#include "side.h"
// WP-238 FR1 variant: ClassTemplate friend with sibling `using namespace acme;` in `legacy`.
// clang++-19: unqualified `template <class U> friend class XT;` ignores sibling
// using-directive and declares `legacy::XT`, whereas `::acme::XT` befriends `acme::XT` -> must differ.
namespace acme { template <class U> struct XT {}; }
namespace legacy {
using namespace acme;
struct C {
#ifdef B
  template <class U> friend class ::acme::XT;
#else
  template <class U> friend class XT;
#endif
};
}
