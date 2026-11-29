#include "side.h"
template <class T> auto g1(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));
template <class T> auto g2(T t) -> decltype(static_cast<T>(t));
#ifdef B
template <class T> auto g3(T t) -> decltype(static_cast<T>(t) + 1);
#else
template <class T> auto g3(T t) -> decltype(static_cast<T>(t));
#endif
template <class T> auto g4(T t) -> decltype(static_cast<T>(t));
