#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> int g(T t) { using X = decltype(({ (U<T> *)0; })); return __is_same(X, int *); }
#else
template <class T> int g(T t) { using X = decltype(({ (T *)0; })); return __is_same(X, int *); }
#endif
