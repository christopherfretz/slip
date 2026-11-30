// std: c++20
#include "side.h"
// WP-126 FR3 (Kiln K4, probe n5, pending Kiln): one parameter against two.
struct O {
  template<class U> struct In;
  struct S {
#ifdef B
    template<class U, class V> friend struct In;
#else
    template<class U> friend struct In;
#endif
  };
};
