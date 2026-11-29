#include "side.h"
template <class V> struct Box1 { V v; };
#ifdef B
template <class T> int g(T) { using X = decltype(({ auto [a] = Box1<__typeof_unqual__(T)>{}; &a; })); return __is_same(X, int *); }
#else
template <class T> int g(T) { using X = decltype(({ auto [a] = Box1<T>{}; &a; })); return __is_same(X, int *); }
#endif
