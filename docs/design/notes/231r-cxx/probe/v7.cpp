#include "../head.h"
template <class T> struct W { template <void_t<typename T::Nope> *P = nullptr> struct I {}; };
W<n::S>::I<> w;
