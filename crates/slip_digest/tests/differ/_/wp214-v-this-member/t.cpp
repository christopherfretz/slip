#include "side.h"
// WP-214 variant: a dependent `this->` member access in a pattern mem-initializer, resolved per instantiation in the dependent base: this->v vs this->w.
template<class T> struct Bs { int v = 1, w = 2; };
#ifdef B
template<class T> struct S : Bs<T> { int a; S() : a(this->w) {} };
#else
template<class T> struct S : Bs<T> { int a; S() : a(this->v) {} };
#endif
