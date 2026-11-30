#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): moving an overload before a template's
// forward declaration changes the forward declaration's found set even though
// the defining declaration's found set is unchanged.
int f(int);
#ifdef B
long f(long);
#endif
template<class T> auto g(T t) -> decltype(f(t));
#ifndef B
long f(long);
#endif
template<class T> auto g(T t) -> decltype(f(t)) { return f(t); }
