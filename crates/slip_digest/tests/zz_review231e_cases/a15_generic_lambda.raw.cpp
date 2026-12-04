// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
inline auto l = [](auto u) { GA3 g{u}; (void)g; return 0; };
int k = l(n::S{});
