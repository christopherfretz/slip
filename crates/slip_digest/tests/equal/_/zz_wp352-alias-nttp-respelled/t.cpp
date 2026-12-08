#include "side.h"
// Review probe (WP-352, Kiln WP-4824): the same member alias with a dependent non-type argument, spaced differently on side B, compares equal and determinate.
int f(int);
namespace n { constexpr int k = 0; }
template <int N> struct S {};
#ifdef B
template <class T> struct M { using A = S< sizeof ( f ( T ( ) ) ) + n :: k >; };
#else
template <class T> struct M { using A = S<sizeof(f(T())) + n::k>; };
#endif
