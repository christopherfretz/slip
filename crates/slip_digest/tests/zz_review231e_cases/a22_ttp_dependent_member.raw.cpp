// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class Q> struct H { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; };
template <class P> struct W { static void m() { typename P::template GA3 g{n::S{}}; (void)g; } };
void k() { W<H<int>>::m(); }
