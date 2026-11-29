// std: c++20
#include "side.h"
// WP-126 FR1 (WA1 equal control): qualified friend class template differing only in its template parameter's name must stay equal.
namespace N { template<class U> class X; }
struct S {
#ifdef B
  template<class V> friend class N::X;
#else
  template<class U> friend class N::X;
#endif
};
