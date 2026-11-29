#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): moving an overload before a forward
// declaration changes the forward declaration's trailing requires-clause
// found set even though the defining declaration's is unchanged.
char f(int);
#ifdef B
long f(long);
#endif
template<class T> void g(T t) requires (sizeof(f(t)) == 1);
#ifndef B
long f(long);
#endif
template<class T> void g(T t) requires (sizeof(f(t)) == 1) {}
