#include "side.h"
// §4.6 ArgView `Template.0`: A against K.
template <class T> struct A {}; template <class T> struct K {}; template <template <class> class P, class T> struct X {};
#ifdef B
template <class T> struct S { X<K, T> m; };
#else
template <class T> struct S { X<A, T> m; };
#endif
