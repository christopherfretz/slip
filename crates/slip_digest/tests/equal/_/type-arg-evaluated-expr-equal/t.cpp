#include "side.h"
// WP-106 item 5: evaluated expression argument 1+2 equals 3.
template <int N> struct X {};
#ifdef B
X<3> v;
#else
X<1 + 2> v;
#endif
