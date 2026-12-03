#include "../head.h"
template <class T, int = sizeof(void *)> struct W { static constexpr int v = 1; };
template <class T> struct W<T, sizeof(void_t<typename T::Nope> *)> { static constexpr int v = 2; };
static_assert(W<n::S>::v == 1);
