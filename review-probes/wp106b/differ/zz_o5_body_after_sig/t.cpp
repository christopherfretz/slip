#include "side.h"
template <class T> auto f(T t) -> decltype(static_cast<T>(t));
template <class T> auto h(T t) { decltype(static_cast<T>(t)) x = t; return x; }
#ifdef B
template <class T> auto g(T t) { decltype(static_cast<__typeof_unqual__(T)>(t)) x = t; return x; }
#else
template <class T> auto g(T t) { decltype(static_cast<T>(t)) x = t; return x; }
#endif
template <class T> auto k(T t) { decltype(static_cast<T>(t)) x = t; return x; }
