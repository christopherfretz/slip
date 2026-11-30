#include "side.h"
// §4.6 ArgView `Profile.0`: sizeof(T) against sizeof(T) + 1.
template <unsigned long N> struct X {};
#ifdef B
template <class T> struct S { X<sizeof(T) + 1> m; };
#else
template <class T> struct S { X<sizeof(T)> m; };
#endif
