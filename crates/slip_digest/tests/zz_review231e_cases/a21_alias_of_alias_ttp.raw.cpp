// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <template <class...> class TT> struct W { template <class T> using A = TT<T>; static void m() { A g{n::S{}}; (void)g; } };
void k() { W<GA3>::m(); }
