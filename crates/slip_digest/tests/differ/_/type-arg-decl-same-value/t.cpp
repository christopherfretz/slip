#include "side.h"
// WP-106 item 5: declaration argument &a against &b of same value.
int a = 0; int b = 0; template <int *P> struct X {};
#ifdef B
X<&b> v;
#else
X<&a> v;
#endif
