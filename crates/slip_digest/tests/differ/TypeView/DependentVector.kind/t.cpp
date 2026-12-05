#include "side.h"
// §4.3 TypeView `DependentVector.kind`: Generic against Ext.
#ifdef B
template <int N> struct S { typedef int V __attribute__((ext_vector_type(N))); V m; };
#else
template <int N> struct S { typedef int V __attribute__((vector_size(N))); V m; };
#endif
