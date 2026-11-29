#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T, U<T> *N> void g(T);
#else
template <class T, T *N> void g(T);
#endif
