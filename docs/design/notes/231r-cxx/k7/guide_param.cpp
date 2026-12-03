#include "../head.h"
template <class T> struct W { W(T, void *) {} };
template <class T> W(T, void_t<typename T::Nope> *) -> W<T>;
template <class T> W(T, ...) -> W<int>;
W w{n::S{}, nullptr};
