// std: c++20
#include "side.h"
// WP-126 FR1 (WA1 pair 1): qualified friend class template's own head differs (`class U` vs `int U`).
namespace N { template<class U> class X; }
struct S {
#ifdef B
  template<int U> friend class N::X;
#else
  template<class U> friend class N::X;
#endif
};
