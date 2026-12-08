#include "side.h"
// Review probe (WP-352, Kiln WP-4824): a member alias whose non-type argument is a dependent call. Side B adds an overload to the found set of `f`; the alias must differ, not compare equal.
int f(int);
#ifdef B
long f(long);
#endif
template <int N> struct S {};
template <class T> struct M { using A = S<sizeof(f(T()))>; };
