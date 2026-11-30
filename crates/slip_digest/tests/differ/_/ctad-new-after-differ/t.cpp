#include "side.h"
// WP-106 FR2 (SF1 / p12): decltype(new A(t)) vs decltype(new K(t)) after f(new A(t)) differs determinately.
template <class T> struct A { A(T); };
template <class T> struct K { K(T); };
template <class T> auto f(T t) -> decltype(new A(t));
#ifdef B
template <class T> auto g(T t) -> decltype(new K(t));
#else
template <class T> auto g(T t) -> decltype(new A(t));
#endif
