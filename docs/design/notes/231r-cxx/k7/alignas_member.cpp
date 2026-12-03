#include "../head.h"
template <class T> struct W { alignas(sizeof(void_t<typename T::Nope> *)) char c; };
W<n::S> w;
