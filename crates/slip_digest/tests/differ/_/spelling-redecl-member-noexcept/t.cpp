#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): moving an overload before a class
// template's in-class member declaration changes the in-class declaration's
// noexcept found set even though the out-of-line definition's is unchanged.
int f(int) noexcept(true);
#ifdef B
long f(long) noexcept(false);
#endif
template<class T> struct S { void m(T t) noexcept(noexcept(f(t))); };
#ifndef B
long f(long) noexcept(false);
#endif
template<class T> void S<T>::m(T t) noexcept(noexcept(f(t))) {}
