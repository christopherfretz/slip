#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): moving an overload before a class
// template's forward declaration changes the forward declaration's requires
// clause found set even though the defining declaration's is unchanged.
int f(int);
#ifdef B
char f(long);
#endif
template<class T> requires (sizeof(f(T())) == 1) struct S;
#ifndef B
char f(long);
#endif
template<class T> requires (sizeof(f(T())) == 1) struct S {};
