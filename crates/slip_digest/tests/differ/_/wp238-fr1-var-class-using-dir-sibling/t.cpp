// std: c++20
#include "side.h"
// WP-238 FR1 variant: Class friend (in non-template C and template S) with sibling
// `using namespace acme;` inside `legacy`.
// clang++-19: unqualified `friend class X;` ignores sibling using-directive and
// declares `legacy::X`, whereas `::acme::X` befriends `acme::X` -> must differ.
namespace acme { struct X {}; }
namespace legacy {
using namespace acme;
struct C {
#ifdef B
  friend class ::acme::X;
#else
  friend class X;
#endif
};
template <class T> struct S {
#ifdef B
  friend class ::acme::X;
#else
  friend class X;
#endif
};
}
