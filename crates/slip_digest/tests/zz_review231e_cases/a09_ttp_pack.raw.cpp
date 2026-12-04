// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <template <class...> class... TT> void f() { ((void)TT{n::S{}}, ...); }
template void f<GA3>();
