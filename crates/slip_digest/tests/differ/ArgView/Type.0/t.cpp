#include "side.h"
// §4.6 ArgView `Type.0`: int against long.
template <class T, class U> struct X {};
#ifdef B
template <class T> struct S { X<T, long> m; };
#else
template <class T> struct S { X<T, int> m; };
#endif
