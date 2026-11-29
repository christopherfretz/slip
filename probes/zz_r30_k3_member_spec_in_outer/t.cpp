#include "side.h"
template <class T> struct O { template <class V> struct I { static constexpr int v = 0; }; };
#ifdef B
template <> template <> struct O<int>::I<__typeof_unqual__(_Atomic int)> { static constexpr int v = 1; };
#else
template <> template <> struct O<int>::I<_Atomic int> { static constexpr int v = 1; };
#endif
