#include "side.h"
#ifdef B
template <class T> struct G { _BitInt(8 + __is_same(__typeof_unqual__(T), int)) m; };
template <class T> void g(T, _BitInt(8 + __is_same(T, int)));
#else
template <class T> void g(T, _BitInt(8 + __is_same(T, int)));
template <class T> struct G { _BitInt(8 + __is_same(__typeof_unqual__(T), int)) m; };
#endif
