#include "side.h"
// §4.3 TypeView `Auto.args`: C<int> auto against C<long> auto.
template <class T, class U> concept C = true;
#ifdef B
template <class T> C<long> auto f(T);
#else
template <class T> C<int> auto f(T);
#endif
