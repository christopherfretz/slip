// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T> struct O { void f() noexcept(sizeof(AD<T>) > 0) {} };
bool b = noexcept(O<n::S>{}.f());
