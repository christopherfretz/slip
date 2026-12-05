#include "../head.h"
template <class T, void_t<typename T::Nope> *P = nullptr> struct W {};
W<n::S> w;
