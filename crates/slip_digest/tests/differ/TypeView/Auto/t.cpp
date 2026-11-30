#include "side.h"
// §4.3 TypeView `Auto`: undeduced auto return type against int.
#ifdef B
template <class T> int f(T);
#else
template <class T> auto f(T);
#endif
