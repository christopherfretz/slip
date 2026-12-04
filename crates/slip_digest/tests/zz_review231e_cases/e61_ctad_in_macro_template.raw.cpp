// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
#define MK2(v) template <class U> void v(U u) { GA3 g{u}; (void)g; }
MK2(f)
template void f(n::S);
