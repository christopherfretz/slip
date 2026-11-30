#include "side.h"
// §4.6 ArgView `Type`: type argument against profile argument.
template <int N, class T> int g(T);
template <class U, class T> int g(T);
template <template <class> class P, class T> int g(T);
template <class T> struct A {};
template <class T> struct K {};
#ifdef B
template <class T> int f(T t) { return g<sizeof(T)>(t); }
#else
template <class T> int f(T t) { return g<int>(t); }
#endif
