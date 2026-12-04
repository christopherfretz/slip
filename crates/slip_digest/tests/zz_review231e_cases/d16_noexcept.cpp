// std: c++20
#include "head.h"
template <class T, class U = VT(typename T::X)> using AD = int;
template <class T> void h() noexcept(sizeof(AD<T>) > 0) {}
void k() { h<n::S>(); }
