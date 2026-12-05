#include "../head.h"
template <int> struct B {};
template <class T> struct W { B<sizeof(void_t<typename T::Nope> *)> m; };
W<n::S> w;
