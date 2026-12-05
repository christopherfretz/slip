// std: c++20
#include "side.h"
// WP-238 FR1 variant: ClassTemplate friend (in non-template C and template S) across
// global `::`, nested ns, ns alias, inline ns, and child `using namespace sub;`.
// clang++-19: each pair resolves to the exact same class template -> equal.
template <class U> struct XTG {};
namespace outer {
namespace inner { inline namespace v1 { template <class U> struct XTI {}; } }
}
namespace alias = outer::inner;
namespace legacy {
namespace sub { template <class U> struct XTS {}; }
using namespace sub;
struct C {
#ifdef B
  template <class U> friend class alias::XTI;
  template <class U> friend class ::outer::inner::v1::XTI;
  template <class U> friend class ::legacy::sub::XTS;
#else
  template <class U> friend class ::outer::inner::XTI;
  template <class U> friend class outer::inner::XTI;
  template <class U> friend class XTS;
#endif
};
template <class T> struct S {
#ifdef B
  template <class U> friend class alias::XTI;
  template <class U> friend class ::outer::inner::v1::XTI;
#else
  template <class U> friend class ::outer::inner::XTI;
  template <class U> friend class outer::inner::XTI;
#endif
};
}
struct CG {
#ifdef B
  template <class U> friend class ::XTG;
#else
  template <class U> friend class XTG;
#endif
};
