#include "side.h"
// §4.3 TypeView `InjectedClassName`: injected name against S<T>.
#ifdef B
template <class T> struct S { S<T> *p; };
#else
template <class T> struct S { S *p; };
#endif
