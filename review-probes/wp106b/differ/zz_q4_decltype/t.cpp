#include "side.h"
#ifdef B
template <class T> void g(T &t, __typeof_unqual__(decltype(t)) *);
#else
template <class T> void g(T &t, decltype(t) *);
#endif
