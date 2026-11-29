// std: c++20
#include "side.h"
// WP-126 FR1 (WA1 pair 2): qualified friend class template's own head requires-clause differs.
template<class T> concept C = sizeof(T) == 4;
namespace N { template<class U> class X; }
struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> friend class N::X;
#endif
};
