#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 3 / BUG B: default template arguments):
// Default template arguments with dependent or _Atomic/address_space typeof_unqual
// must be refused instead of silently canonicalising to T / _Atomic int.
// WP-218: Kiln WP-3800 fixed K9 at the pin `76435783a`,
// so the TU is no longer refused; side A and side B are the same file and
// the pair is equal (clang 19 checked with `-DPROOF`).
template <class T, class D = __typeof_unqual__(T)> struct DefDep {};
template <class T = __typeof_unqual__(_Atomic int)> struct DefAtomic {};
template <class T = __typeof_unqual__(__attribute__((address_space(1))) int)> struct DefAs {};
template <class T, class D = __typeof_unqual__(T)> void fn_def(T);
template <class T, class D = T> struct DefClean {};
