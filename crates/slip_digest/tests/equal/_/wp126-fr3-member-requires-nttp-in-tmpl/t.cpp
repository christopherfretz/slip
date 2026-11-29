// std: c++20
#include "side.h"
// WP-126 FR3 (SF2, probe r3; kills M4b): a member class template of a class template,
// befriended from a member class template, requalified: the profile's non-type
// parameter depth is relative to the friend's head (`expr_profile.rs` `D_NTTP`).
template<class T> struct O {
  template<int v> requires (v > 0) struct In;
  template<class V> struct S {
#ifdef B
    template<int v> requires (v > 0) friend struct O::In;
#else
    template<int v> requires (v > 0) friend struct In;
#endif
  };
};
O<int>::S<long> s;
