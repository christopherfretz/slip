// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 5 - nested TTP outer param depth differ):
// changing an outer parameter reference inside a nested TTP head (T at depth 0 vs
// U at depth 1) must change the befriending class and friend unit.
template<class T> struct Outer {
  template<class U> struct Mid {
#ifdef B
    template<class A, template<U, A> class TT> struct Target;
#else
    template<class A, template<T, A> class TT> struct Target;
#endif
    template<class V> struct Inner {
#ifdef B
      template<class A, template<U, A> class TT> friend struct Mid::Target;
#else
      template<class A, template<T, A> class TT> friend struct Mid::Target;
#endif
    };
  };
};
Outer<int>::Mid<long>::Inner<short> inst;
