#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> auto g(T t) -> decltype(static_cast<T>(t));
#ifdef B
template <class T> auto g(T t) -> decltype(static_cast<U<T>>(t)) { return t; }
#else
template <class T> auto g(T t) -> decltype(static_cast<T>(t)) { return t; }
#endif
