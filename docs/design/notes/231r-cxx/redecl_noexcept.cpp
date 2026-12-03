#include "head.h"
template <class T> int rn(T) noexcept(sizeof(VT(typename T::X) *) > 0);
template <class T> int rn(T) noexcept(sizeof(VT(typename T::X) *) > 0) { return 0; }
int u = rn(n::S{});
