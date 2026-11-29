#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class X> struct Bx {};
#ifdef B
template <class T> struct S : Bx<U<T>> {};
#else
template <class T> struct S : Bx<T> {};
#endif
