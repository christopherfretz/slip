#include "side.h"
// §4.3 TypeView `InjectedClassName.injected`: sugar.
#ifdef B
template <class T> struct S { using Self = S<T>; };
#else
template <class T> struct S { using Self = S; };
#endif
