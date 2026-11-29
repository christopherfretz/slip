#include "side.h"
#ifdef B
template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));
#else
template <class T> void g(T, _BitInt(8 + __is_same(T, int)));
#endif
