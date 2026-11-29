// std: c++20
#include "side.h"
// WP-126 FR1 (WA1 pair 4): qualified member friend class template's own head in an instantiated class template.
struct O { template<class U> struct In; };
template<class T> struct S {
#ifdef B
  template<int U> friend struct O::In;
#else
  template<class U> friend struct O::In;
#endif
};
S<int> s;
