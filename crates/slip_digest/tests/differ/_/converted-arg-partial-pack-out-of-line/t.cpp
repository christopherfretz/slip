#include "side.h"
// WP-315: the written qualifier of this member function of a variadic partial names a different same-valued constant in B.
namespace n { constexpr int k = 0; constexpr int j = 0; constexpr int m = 0; }
#ifdef B
template <class, int...> struct P { void f(); };
template <class T> struct P<T, 0> { void f(); };
template <class T> void P<T, n::j>::f() {}
#else
template <class, int...> struct P { void f(); };
template <class T> struct P<T, 0> { void f(); };
template <class T> void P<T, n::k>::f() {}
#endif
