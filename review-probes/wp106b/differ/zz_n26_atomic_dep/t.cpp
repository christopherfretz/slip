#include "side.h"
#ifdef B
template <class T> struct S { __typeof_unqual__(_Atomic(T)) *m; };
#else
template <class T> struct S { _Atomic(T) *m; };
#endif
