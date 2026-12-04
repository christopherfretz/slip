// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <template <class...> class TT = GA3> void f() { TT g{n::S{}}; (void)g; }
template void f<>();
