#include "side.h"
template <class T> struct A { A(T); };
template <class T> auto g(T t) -> decltype(new A(t));
