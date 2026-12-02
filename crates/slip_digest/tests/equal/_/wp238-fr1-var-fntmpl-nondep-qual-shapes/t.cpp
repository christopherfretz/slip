// std: c++20
#include "side.h"
// WP-238 FR1 variant: non-dependent FunctionTemplate friend across global `::`,
// nested ns, ns alias, and inline ns.
// clang++-19: each pair resolves to the exact same FunctionTemplate -> equal.
template <class U> int hg(U);
namespace outer {
namespace inner { inline namespace v1 { template <class U> int hi(U); } }
}
namespace alias = outer::inner;
struct C {
#ifdef B
  template <class U> friend int ::hg(U);
  template <class U> friend int alias::hi(U);
  template <class U> friend int ::outer::inner::v1::hi(U);
#else
  template <class U> friend int hg(U);
  template <class U> friend int ::outer::inner::hi(U);
  template <class U> friend int outer::inner::hi(U);
#endif
};
