#include "side.h"
template <class T, class U> struct X { static constexpr int v = 0; };
#ifdef B
template <class T> struct X<T, __typeof_unqual__(T)> { static constexpr int v = 1; };
#else
template <class T> struct X<T, T> { static constexpr int v = 1; };
#endif
