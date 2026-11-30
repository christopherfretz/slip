#include "side.h"
// WP-106 item 1 (§4.2 rule 1): N + 1 against 1 + N are distinct profiles.
#ifdef B
template <int N> struct A { int a[1 + N]; };
#else
template <int N> struct A { int a[N + 1]; };
#endif
