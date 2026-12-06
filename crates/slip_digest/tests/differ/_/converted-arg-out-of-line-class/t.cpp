#include "side.h"
// WP-315: the written qualifier of this nested class names a different same-valued constant in B.
namespace n { constexpr int k = 0; constexpr int j = 0; }
#ifdef B
template <class T, int I> struct P { struct In; };
template <class T> struct P<T, 0> { struct In; };
template <class T> struct P<T, n::j>::In { int m; };
#else
template <class T, int I> struct P { struct In; };
template <class T> struct P<T, 0> { struct In; };
template <class T> struct P<T, n::k>::In { int m; };
#endif
