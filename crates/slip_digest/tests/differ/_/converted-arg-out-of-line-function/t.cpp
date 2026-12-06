#include "side.h"
// WP-315: the written qualifier of this member function names a different same-valued constant in B.
namespace n { constexpr int k = 0; constexpr int j = 0; }
#ifdef B
template <class T, int I> struct P { void f(); };
template <class T> struct P<T, 0> { void f(); };
template <class T> void P<T, n::j>::f() {}
#else
template <class T, int I> struct P { void f(); };
template <class T> struct P<T, 0> { void f(); };
template <class T> void P<T, n::k>::f() {}
#endif
