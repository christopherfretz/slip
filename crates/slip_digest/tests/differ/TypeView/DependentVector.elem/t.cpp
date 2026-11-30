#include "side.h"
// §4.3 TypeView `DependentVector.elem`.
#ifdef B
template <int N> struct S { typedef long V __attribute__((vector_size(N))); V m; };
#else
template <int N> struct S { typedef int V __attribute__((vector_size(N))); V m; };
#endif
