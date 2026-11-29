#include "side.h"
template <class T> using I = T;
template <class T> int h(T);
#ifdef B
template <class T> int g(T t) { return h<I<T>>(t); }
#else
template <class T> int g(T t) { return h<T>(t); }
#endif
