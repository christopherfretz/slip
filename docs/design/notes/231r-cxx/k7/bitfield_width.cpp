#include "../head.h"
template <class T> struct W { int b : sizeof(void_t<typename T::Nope> *); };
W<n::S> w;
