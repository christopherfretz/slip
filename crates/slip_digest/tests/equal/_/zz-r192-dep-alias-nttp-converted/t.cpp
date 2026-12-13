#include "side.h"
// Review probe (WP-5197): inside a template, an alias specialisation whose
// non-type argument is written `1 + 2` or `3` converts to the same argument;
// the written spelling is out of the digest.
template<class T, int N> struct Y {};
template<class T, int N = 4> using I = Y<T, N>;
#ifdef B
template<class T> struct S { I<T, 3> m; I<T> d; };
#else
template<class T> struct S { I<T, 1 + 2> m; I<T, 4> d; };
#endif
