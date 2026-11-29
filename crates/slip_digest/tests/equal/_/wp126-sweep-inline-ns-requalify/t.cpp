// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 4 - inline namespace): friend class-template
// and member class-template requalified with and without inline namespace segment.
namespace N {
inline namespace V1 {
template<class U = int> requires (sizeof(U) > 0) class X;
struct M { int f(int); };
template<class T> struct O {
  template<class U> struct In;
  template<class W> struct S {
#ifdef B
    template<class U> requires (sizeof(U) > 0) friend class N::V1::X;
    template<class U> friend struct N::O<T>::In;
    friend int N::V1::M::f(int);
#else
    template<class U> requires (sizeof(U) > 0) friend class X;
    template<class U> friend struct In;
    friend int M::f(int);
#endif
  };
};
}
struct Outside {
#ifdef B
  template<class U> requires (sizeof(U) > 0) friend class N::V1::X;
#else
  template<class U> requires (sizeof(U) > 0) friend class N::X;
#endif
};
}
N::O<int>::S<long> os;
