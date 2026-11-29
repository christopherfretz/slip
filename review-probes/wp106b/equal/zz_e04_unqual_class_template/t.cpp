#include "side.h"
template <class T> struct W {};
#ifdef B
template <class T> struct S { __typeof_unqual__(W<T>) m; };
#else
template <class T> struct S { W<T> m; };
#endif
