#include "../head.h"
template <class T> struct W { using t = void_t<typename T::Nope> *; };
W<n::S> w;
