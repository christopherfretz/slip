// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <template <class...> class... TT> struct W { static int m() { return (TT<n::S>{} + ...); } };
int u = W<AD>::m();
