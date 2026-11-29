// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 5 - nested TTP referencing outer & own params):
// TTP nested template-head carries NTTPs typed by outer depth 0 (T), depth 1 (U),
// and friend head's own parameter (A) across requalification at depth 2 vs depth 3.
template<class T> struct Outer {
  template<class U> struct Mid {
    template<class A, template<T, U, A> class TT> struct Target;
    template<class V> struct Inner {
#ifdef B
      template<class A, template<T, U, A> class TT> friend struct Mid::Target;
#else
      template<class A, template<T, U, A> class TT> friend struct Target;
#endif
    };
  };
};
Outer<int>::Mid<long>::Inner<short> inst;
