#include "side.h"
// WP-126 FR3 (SF2): a member class template of a class template whose head's
// type-constraint argument names an own parameter, befriended from a member
// class template, requalified. The two sides' heads sit at different depths
// (side A writes the target's head, side B its own), so every depth the head
// writes must be relative to it. Written for the review's M3 (`refs.rs`'s
// depth), which it does not reach: no friend head writes a template
// parameter as a `ref` (see `docs/wp/WP-126.md`, fix round 3).
template<class T, class U> concept Same = __is_same(T, U);
template<class T> struct O {
  template<class U, Same<U> W> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Same<U> W> friend struct O::In;
#else
    template<class U, Same<U> W> friend struct In;
#endif
  };
};
O<int>::S<long> s;
