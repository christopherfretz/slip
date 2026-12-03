#include "../head.h"
template <class T> struct W { static_assert(sizeof(void_t<typename T::Nope> *) > 0); };
W<n::S> w;
