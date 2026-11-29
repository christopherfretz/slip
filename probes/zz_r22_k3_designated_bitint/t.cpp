#include "side.h"
struct Agg { int n; };
#ifdef B
template <class T> void g(T, _BitInt(8 + Agg{.n = __is_same(__typeof_unqual__(T), int)}.n));
#else
template <class T> void g(T, _BitInt(8 + Agg{.n = __is_same(T, int)}.n));
#endif
