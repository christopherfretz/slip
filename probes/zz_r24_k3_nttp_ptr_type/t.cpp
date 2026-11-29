#include "side.h"
#ifdef B
template <class T, __typeof_unqual__(T) *P> void g(T);
#else
template <class T, T *P> void g(T);
#endif
