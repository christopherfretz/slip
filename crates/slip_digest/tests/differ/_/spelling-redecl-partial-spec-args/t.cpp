// std: c++20
#include "side.h"
// WP-122 FR2 W1 (For Kiln #2, probe fk2_args.cpp): a redeclared partial
// specialisation whose definition's `args_as_written` sees an overload added
// after the forward declaration. Kiln returns early before
// `set_args_as_written` (`kiln_sema/src/templ/spec.rs:632-656`).
char f(int);
template <class T, int N> struct P;
template <class T> struct P<T*, sizeof(f(T()))>;
#ifdef B
long f(long);
#endif
template <class T> struct P<T*, sizeof(f(T()))> { int x; };
