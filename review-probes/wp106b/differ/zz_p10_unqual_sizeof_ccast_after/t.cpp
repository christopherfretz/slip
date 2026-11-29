#include "side.h"
template <class T> auto f(T t) -> decltype(static_cast<T>(t));
#ifdef B
template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));
#else
template <class T> auto g(T t) -> decltype(static_cast<T>(t));
#endif
