#include "side.h"
// §4.3 BuiltinType `Dependent`: dependent expression type against int.
#ifdef B
template <class T> void f(T t) { (void)0; }
#else
template <class T> void f(T t) { (void)(t + t); }
#endif
