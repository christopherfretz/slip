// std: c++20
#include "side.h"
// WP-238 FR1 variant: Class friend (in non-template C and template S) across
// global `::`, nested ns, ns alias, and inline ns.
// clang++-19: each pair resolves to the exact same class -> equal.
struct XG {};
namespace outer {
namespace inner { inline namespace v1 { struct XI {}; } }
}
namespace alias = outer::inner;
namespace legacy {
struct C {
#ifdef B
  friend class ::XG;
  friend class alias::XI;
  friend class ::outer::inner::v1::XI;
#else
  friend class ::XG;
  friend class ::outer::inner::XI;
  friend class outer::inner::XI;
#endif
};
template <class T> struct S {
#ifdef B
  friend class ::XG;
  friend class alias::XI;
  friend class ::outer::inner::v1::XI;
#else
  friend class ::XG;
  friend class ::outer::inner::XI;
  friend class outer::inner::XI;
#endif
};
}
struct CG {
#ifdef B
  friend class ::XG;
#else
  friend class XG;
#endif
};
