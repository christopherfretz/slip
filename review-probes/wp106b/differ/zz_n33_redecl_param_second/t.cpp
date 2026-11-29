#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> struct W {};
template <class T> void g(W<T>);
#ifdef B
template <class T> void g(W<U<T>>) {}
#else
template <class T> void g(W<T>) {}
#endif
