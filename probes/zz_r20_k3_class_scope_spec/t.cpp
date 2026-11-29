#include "side.h"
#ifdef B
template <class T> struct O { template <class V> struct I { static constexpr int v = 0; }; template <> struct I<__typeof_unqual__(T)> { static constexpr int v = 1; }; };
#else
template <class T> struct O { template <class V> struct I { static constexpr int v = 0; }; template <> struct I<T> { static constexpr int v = 1; }; };
#endif
