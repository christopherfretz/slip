#include "side.h"
// WP-214: `template<class T> S<T>::S() : x(1) {}` vs `: x(2)`: the pattern defined out of line.
template<class T> struct S { int x; S(); };
#ifdef B
template<class T> S<T>::S() : x(2) {}
#else
template<class T> S<T>::S() : x(1) {}
#endif
