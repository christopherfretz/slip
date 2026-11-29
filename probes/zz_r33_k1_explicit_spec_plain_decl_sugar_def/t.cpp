#include "side.h"
template <class T> struct X { static constexpr int v = 0; };
template <> struct X<_Atomic int>;
#ifdef B
template <> struct X<__typeof_unqual__(_Atomic int)> { static constexpr int v = 1; };
#else
template <> struct X<_Atomic int> { static constexpr int v = 1; };
#endif
