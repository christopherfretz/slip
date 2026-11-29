#include "side.h"
template <class T> constexpr int vt = 0;
#ifdef B
template <> constexpr int vt<__typeof_unqual__(_Atomic int)> = 1;
#else
template <> constexpr int vt<_Atomic int> = 1;
#endif
int use = vt<int>;
