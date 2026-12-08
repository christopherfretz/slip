#include "side.h"
// Review probe (WP-348, Kiln WP-4785): `f(t)` (ADL open) against `(f)(t)`
// (ADL closed). Both are unqualified calls with a type-dependent argument,
// so both defer and both write the dependent-lookup bit set; the spellings
// still differ in what instantiation can find, so `h` must not compare equal.
namespace n { struct S {}; int f(S); }
int f(...);
#ifdef B
template<class T> int h(T t) { return (f)(t); }
#else
template<class T> int h(T t) { return f(t); }
#endif
