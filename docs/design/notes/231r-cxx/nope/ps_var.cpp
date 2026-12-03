#include "../head.h"
template <class T, class = void> constexpr int pv = 0;
template <class T> constexpr int pv<T, void_t<typename T::Nope>> = 0;
int u = pv<n::S>;
