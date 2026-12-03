#include "head.h"
template <class P> struct C { template <class T, VT(typename T::X) *Q = nullptr> int g(T); };
template <class P> template <class T, VT(typename T::X) *Q> int C<P>::g(T) { return 0; }
int u = C<int>{}.g(n::S{});
