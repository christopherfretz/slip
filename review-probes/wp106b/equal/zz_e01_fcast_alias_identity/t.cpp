#include "side.h"
template <class T> using I = T;
#ifdef B
template <class T> auto g(T t) -> decltype(I<T>(t));
#else
template <class T> auto g(T t) -> decltype(T(t));
#endif
