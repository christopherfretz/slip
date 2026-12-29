#include "side.h"
// WP-953: the front end keeps the qualifier of `p->A::~A()` (its WP-6864), so the unit has no cause left; another destroyed type is a difference.
struct A {}; struct B2 {};
#ifdef B
template<class T, class U> void f(T* p) { p->B2::~B2(); }
#else
template<class T, class U> void f(T* p) { p->A::~A(); }
#endif
