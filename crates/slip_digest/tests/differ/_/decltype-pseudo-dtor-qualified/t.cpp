#include "side.h"
// §4.4, F5 (WP-036): `decltype(p->~T())` against `decltype(p->T::~T())` in a signature. Until WP-923 the front end kept no qualifier here and side A was indeterminate.

#ifdef B
template<class T, class U> auto f(T* p) -> decltype(p->~T());
#else
template<class T, class U> auto f(T* p) -> decltype(p->T::~T());
#endif
