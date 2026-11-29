#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class X> void h(int);
#ifdef B
template <class T> struct S { friend void h<U<T>>(int); };
#else
template <class T> struct S { friend void h<T>(int); };
#endif
