#include "../head.h"
template <class T> using A = void_t<typename T::Nope> *;
A<n::S> a;
