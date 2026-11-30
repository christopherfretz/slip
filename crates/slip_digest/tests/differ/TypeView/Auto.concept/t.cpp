#include "side.h"
// §4.3 TypeView `Auto.concept`: C1 auto against C2 auto.
template <class T> concept C1 = true; template <class T> concept C2 = true;
#ifdef B
template <class T> C2 auto f(T);
#else
template <class T> C1 auto f(T);
#endif
