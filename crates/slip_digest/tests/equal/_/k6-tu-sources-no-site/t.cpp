#include "side.h"
// WP-191 fix round 5: value-dependent explicit-specifiers alone refuse
// nothing (`walk::refuse_k6_tu`). `P` has the conditionally explicit
// converting constructors of libc++'s and libstdc++'s `pair`, and a
// guide with one; there is no copy-initialization with class template
// argument deduction and no explicit specialization of such a
// constructor, so the TU is determinate. Direct-initialization, `auto`
// and a functional cast deduce without reading a guide's explicitness.
// Side B spaces the same declarations differently.
template <class T, class U> constexpr bool conv = __is_convertible(T, U);
template <class T1, class T2> struct P {
  T1 first;
  T2 second;
  P(const T1 &a, const T2 &b);
  template <class U1, class U2> explicit(!conv<U1, T1> || !conv<U2, T2>) P(U1 &&a, U2 &&b);
  template <class U1, class U2>
  explicit(!conv<const U1 &, T1> || !conv<const U2 &, T2>) P(const P<U1, U2> &p);
};
template <class T1, class T2> explicit(sizeof(T1) == 0) P(T1, T2) -> P<T1, T2>;
#ifdef B
P<int, long>  p1( 1, 2L );
P  p2( 1, 2 );
P  p3{ 1, 2 };
auto  p4 = P( 1, 2 );
P<long, long>  p5 = p1;
#else
P<int, long> p1(1, 2L);
P p2(1, 2);
P p3{1, 2};
auto p4 = P(1, 2);
P<long, long> p5 = p1;
#endif
#ifdef PROOF
static_assert(__is_same(decltype(p2), P<int, int>));
static_assert(__is_same(decltype(p3), P<int, int>));
static_assert(__is_same(decltype(p4), P<int, int>));
#endif
