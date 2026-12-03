#include "../head.h"
template <class T> struct W { int a[sizeof(void_t<typename T::Nope> *)]; };
W<n::S> w;
