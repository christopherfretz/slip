#include "side.h"
// WP-214: a constructor of a member class of a class template, defined out of line: a pattern.
template<class T> struct O { struct I { int a, b; I(); }; };
#ifdef B
template<class T> O<T>::I::I() : b(1) {}
#else
template<class T> O<T>::I::I() : a(1) {}
#endif
