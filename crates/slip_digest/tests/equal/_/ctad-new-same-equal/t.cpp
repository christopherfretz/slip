#include "side.h"
// WP-106 FR2 (SF1 / e08): identical decltype(new A(t)) is equal and determinate.
#ifdef B
template <class T> struct A { A(T); };
template <class T> auto g(T t) -> decltype(new A(t));
#else
template <class T> struct A { A(T); };
template <class T> auto g(T t) -> decltype(new A(t));
#endif
