#include "side.h"
#ifdef B
template <class T> struct BF { unsigned m : 1 + __is_same(__typeof_unqual__(T), int); };
#else
template <class T> struct BF { unsigned m : 1 + __is_same(T, int); };
#endif
