#include "../head.h"
template <class T> struct W { explicit(sizeof(void_t<typename T::Nope> *) > 0) W(T) {} };
W<n::S> w{n::S{}};
