// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U> struct RT { constexpr int m() requires (sizeof(GA3{U{}}) > 0) { return 1; } };
int u = RT<n::S>{}.m();
