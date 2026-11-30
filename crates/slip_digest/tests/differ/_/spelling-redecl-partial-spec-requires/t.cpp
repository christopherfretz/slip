// std: c++20
#include "side.h"
// WP-122 FR2 W1 (For Kiln #2, probe fk2_sem.cpp): a redeclared partial
// specialisation whose definition's requires-clause sees an overload added
// after the forward declaration. Kiln matches against the forward
// declaration's head (`kiln_sema/src/templ/spec.rs:632-656`) and discards
// the definition's `TemplateParamList` in `Sema::templ.partial_def_head`.
char f(int);
template <class T> struct P { static constexpr int v = 0; };
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
int use() { return P<long*>::v; }
