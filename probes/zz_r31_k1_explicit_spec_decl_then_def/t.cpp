#include "side.h"
template <class T> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<__typeof_unqual__(_Atomic int)>;
#else
template <> struct X<_Atomic int>;
#endif
template <> struct X<_Atomic int> { static constexpr int v = 1; };
