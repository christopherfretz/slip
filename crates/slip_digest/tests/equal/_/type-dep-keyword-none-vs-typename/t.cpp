#include "side.h"
// WP-106 item 2: C++20 down-with-typename canonicalises None to Typename.
#ifdef B
template <class T> struct S { using R = T::x; };
#else
template <class T> struct S { using R = typename T::x; };
#endif
