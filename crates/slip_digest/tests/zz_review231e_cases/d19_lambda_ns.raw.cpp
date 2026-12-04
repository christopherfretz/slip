// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
inline auto l = [](auto t) { AD<decltype(t)> v = 0; return v; };
int u = l(n::S{});
