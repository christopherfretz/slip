// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
int s = sizeof(AD<n::S>);
