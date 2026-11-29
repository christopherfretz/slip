#include "side.h"
template <class V> struct W { static constexpr int k = __is_same(V, int); };
#ifdef B
template <class T> using AW = W<__typeof_unqual__(T)>;
#else
template <class T> using AW = W<T>;
#endif
int use = AW<const int>::k;
