// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T> int f() { return sizeof(AD<T>); }
int u = f<n::S>();
