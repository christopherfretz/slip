// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U> auto f(U u) -> decltype(GA3{u}) { return GA3{u}; }
auto r = f(n::S{});
