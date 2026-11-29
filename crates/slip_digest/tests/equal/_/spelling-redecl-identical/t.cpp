#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): adding a forward declaration of a
// template whose own-spelling facts match the defining declaration's writes
// nothing extra, keeping the unit equal.
int f(int);
long f(long);
#ifdef B
template<class T> auto g(T) -> decltype(f(T{}));
#endif
template<class T> auto g(T t) -> decltype(f(T{})) { return f(t); }
