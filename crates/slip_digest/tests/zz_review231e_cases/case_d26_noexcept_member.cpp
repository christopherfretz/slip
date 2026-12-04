// std: c++20
#include "head.h"
template <class T, class U = VT(typename T::X)> using AD = int;
template <class T> struct W { int m() noexcept(sizeof(AD<T>) > 0) { return 0; } };
int u = W<n::S>{}.m();
