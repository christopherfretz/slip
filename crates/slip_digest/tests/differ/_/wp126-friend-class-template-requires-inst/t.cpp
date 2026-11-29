// std: c++20
#include "side.h"
// WP-126 FR1 (WA1 pair 3): qualified friend class template's own head requires-clause in an instantiated class template.
template<class T> concept C = sizeof(T) == 4;
namespace N { template<class U> class X; }
template<class T> struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> friend class N::X;
#endif
};
S<int> s;
