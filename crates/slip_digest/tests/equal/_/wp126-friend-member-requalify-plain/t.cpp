// std: c++20
#include "side.h"
// WP-126 FR2 (MF, probe o3b, kills B2): requalifying a friend member class
// template in plain enclosing/nested structs must stay equal.
struct O {
  template<class U> struct In;
  struct S {
#ifdef B
    template<class U> friend struct O::In;
#else
    template<class U> friend struct In;
#endif
  };
};
