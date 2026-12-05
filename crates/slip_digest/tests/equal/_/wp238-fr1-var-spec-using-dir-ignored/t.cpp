// std: c++20
#include "side.h"
// WP-238 FR1 variant: Specialization friend (dep & non-dep) with sibling `using namespace acme;`
// inside `legacy`: neither unqualified `g<>` nor qualified `::legacy::g<>` searches sibling
// using-directives (clang 19), so both find only `legacy::g` -> equal.
namespace acme { template <class U> int g(U); }
namespace legacy {
using namespace acme;
template <class U> int g(U);
template <class T> struct S {
#ifdef B
  friend int ::legacy::g<>(S);
#else
  friend int g<>(S);
#endif
};
struct C {
#ifdef B
  friend int ::legacy::g<>(C);
#else
  friend int g<>(C);
#endif
};
}
