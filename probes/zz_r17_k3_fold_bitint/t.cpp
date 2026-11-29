#include "side.h"
#ifdef B
template <class... Ts> void g(_BitInt(8 + (0 + ... + __is_same(__typeof_unqual__(Ts), int))));
#else
template <class... Ts> void g(_BitInt(8 + (0 + ... + __is_same(Ts, int))));
#endif
