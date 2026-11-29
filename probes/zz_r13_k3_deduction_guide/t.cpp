#include "side.h"
template <class T> struct S { template <class V> S(V *); };
#ifdef B
template <class T> S(T *) -> S<__typeof_unqual__(T)>;
#else
template <class T> S(T *) -> S<T>;
#endif
