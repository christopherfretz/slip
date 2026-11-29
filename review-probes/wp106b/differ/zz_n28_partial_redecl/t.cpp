#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T, class V> struct X { static constexpr int v = 0; };
template <class T> struct X<T, T>;
#ifdef B
template <class T> struct X<T, U<T>> { static constexpr int v = 1; };
#else
template <class T> struct X<T, T> { static constexpr int v = 1; };
#endif
