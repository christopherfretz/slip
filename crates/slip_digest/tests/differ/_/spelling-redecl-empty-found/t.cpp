#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): forward declaration's lookup finds
// nothing (ADL-only, `x_due == false`) on side A vs finding `f(int)`
// (matching the definition, `def_due == true`) on side B.
#ifdef B
char f(int);
#endif
template<class T> auto g(T t) -> decltype(f(t));
#ifndef B
char f(int);
#endif
template<class T> auto g(T t) -> decltype(f(t)) { return f(t); }
