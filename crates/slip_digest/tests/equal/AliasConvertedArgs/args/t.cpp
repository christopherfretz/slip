#include "side.h"
// A dependent alias converts the non-type arguments `1 + 2` and `3` to
// the same value. The digest also equates an explicit `4` with its default.
template<class T, int N> struct Y {};
template<class T, int N = 4> using I = Y<T, N>;
#ifdef B
template<class T> struct S { I<T, 3> m; I<T> d; };
#else
template<class T> struct S { I<T, 1 + 2> m; I<T, 4> d; };
#endif
