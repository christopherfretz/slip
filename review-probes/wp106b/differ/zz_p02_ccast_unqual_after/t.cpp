#include "side.h"
template <class T> auto f(T t) -> decltype((T)t);
#ifdef B
template <class T> auto g(T t) -> decltype((__typeof_unqual__(T))t);
#else
template <class T> auto g(T t) -> decltype((T)t);
#endif
