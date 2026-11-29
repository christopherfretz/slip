#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> void g(T, _BitInt(8 + __is_same(U<T>, int)));
#else
template <class T> void g(T, _BitInt(8 + __is_same(T, int)));
#endif
