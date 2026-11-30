#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): moving an overload before a template's
// forward declaration changes the forward declaration's noexcept found set.
int f(int) noexcept(true);
#ifdef B
long f(long) noexcept(false);
#endif
template<class T> void g(T t) noexcept(noexcept(f(t)));
#ifndef B
long f(long) noexcept(false);
#endif
template<class T> void g(T t) noexcept(noexcept(f(t))) {}
