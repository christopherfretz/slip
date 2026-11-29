// std: c++20
#include "side.h"
template<class A1, class A2> struct P {};
using T0 = int;
using T1 = P<T0, T0>;
using T2 = P<T1, T1>;
using T3 = P<T2, T2>;
using T4 = P<T3, T3>;
using T5 = P<T4, T4>;
using T6 = P<T5, T5>;
using T7 = P<T6, T6>;
using T8 = P<T7, T7>;
using T9 = P<T8, T8>;
using T10 = P<T9, T9>;
using T11 = P<T10, T10>;
using T12 = P<T11, T11>;
using T13 = P<T12, T12>;
using T14 = P<T13, T13>;
using T15 = P<T14, T14>;
using T16 = P<T15, T15>;
namespace N {
template<class U, T16* p> struct X;
struct S {
#ifdef B
  template<class U, T16* p> friend struct N::X;
#else
  template<class U, T16* p> friend struct X;
#endif
};
}
