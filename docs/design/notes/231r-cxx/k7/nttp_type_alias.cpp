#include "../head.h"
template <class T, void_t<typename T::Nope> *P = nullptr> using A = T;
A<n::S> a;
