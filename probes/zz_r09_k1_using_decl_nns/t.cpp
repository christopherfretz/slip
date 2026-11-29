#include "side.h"
template <class T> struct Z;
template <> struct Z<int> { static constexpr int w = 1; };
template <> struct Z<_Atomic int> { static constexpr int w = 2; };
#ifdef B
struct D : Z<int>, Z<_Atomic int> { using Z<__typeof_unqual__(_Atomic int)>::w; };
#else
struct D : Z<int>, Z<_Atomic int> { using Z<_Atomic int>::w; };
#endif
int use = D::w;
