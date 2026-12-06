#include "side.h"
// WP-315: the written qualifier of this static data member names a different same-valued constant in B.
namespace n { constexpr int k = 0; constexpr int j = 0; }
#ifdef B
template <class T, int I> struct P { static int s; };
template <class T> struct P<T, 0> { static int s; };
template <class T> int P<T, n::j>::s = 0;
#else
template <class T, int I> struct P { static int s; };
template <class T> struct P<T, 0> { static int s; };
template <class T> int P<T, n::k>::s = 0;
#endif
