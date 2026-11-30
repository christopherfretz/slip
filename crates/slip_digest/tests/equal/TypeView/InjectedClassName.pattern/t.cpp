#include "side.h"
// §4.3 TypeView `InjectedClassName.pattern`: sugar.
#ifdef B
template <class T> struct S { S<T> &self(); };
#else
template <class T> struct S { S &self(); };
#endif
