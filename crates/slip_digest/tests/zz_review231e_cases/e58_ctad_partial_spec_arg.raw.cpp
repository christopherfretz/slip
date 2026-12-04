// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U, class = void> struct PW { static constexpr int v = 1; };
template <class U> struct PW<U, decltype((void)GA3{U{}})> { static constexpr int v = 2; };
int u = PW<n::S>::v;
