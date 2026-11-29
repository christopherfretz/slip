#include "side.h"
#ifdef B
template <class T> void g(T, __typeof_unqual__(typename T::type) *);
#else
template <class T> void g(T, typename T::type *);
#endif
