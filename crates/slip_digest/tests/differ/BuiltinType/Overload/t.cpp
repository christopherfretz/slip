#include "side.h"
// §4.3 BuiltinType `Overload`: overloaded member access against single member.
struct M { void h(int); void h(long); void u(int); };
#ifdef B
template <class T> void f(M m, T t) { m.u(t); }
#else
template <class T> void f(M m, T t) { m.h(t); }
#endif
