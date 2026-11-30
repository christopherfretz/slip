#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 3 / BUG B: default template arguments):
// Default template arguments with dependent or _Atomic/address_space typeof_unqual
// must be refused instead of silently canonicalising to T / _Atomic int.
template <class T, class D = __typeof_unqual__(T)> struct DefDep {};
template <class T = __typeof_unqual__(_Atomic int)> struct DefAtomic {};
template <class T = __typeof_unqual__(__attribute__((address_space(1))) int)> struct DefAs {};
template <class T, class D = __typeof_unqual__(T)> void fn_def(T);
template <class T, class D = T> struct DefClean {};
