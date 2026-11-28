#include "side.h"
// WP-106 item 1 (§4.2 rule 1): same profile spelled with different param names is equal.
#ifdef B
template <int X> struct A { int a[X + 1]; }; template <int Y> struct K { int a[Y + 1]; };
#else
template <int N> struct A { int a[N + 1]; }; template <int M> struct K { int a[M + 1]; };
#endif
