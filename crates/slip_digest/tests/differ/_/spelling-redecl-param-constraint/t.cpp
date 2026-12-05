#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): moving an overload before a forward
// declaration changes a template-parameter constraint's found set even
// though the defining declaration's is unchanged.
template<class T, class U> concept C = true;
char f(int);
#ifdef B
long f(long);
#endif
template<class U, C<decltype(f(U()))> T> void g(U, T);
#ifndef B
long f(long);
#endif
template<class U, C<decltype(f(U()))> T> void g(U, T) {}
