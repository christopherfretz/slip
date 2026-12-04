// std: c++20
#include "head.h"
template <class T, class = void> struct PS { static constexpr int v = 1; };
template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 2; };
template <class T> using PA = PS<T>;
int u = PA<n::S>::v;
