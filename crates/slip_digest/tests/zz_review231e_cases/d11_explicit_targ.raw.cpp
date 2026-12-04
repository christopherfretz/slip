// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T> int g() { return 0; }
int u = g<AD<n::S>>();
