#include "side.h"
// WP-106 fix round 4 (mutant SW-M2): K2 alone in default template
// arguments, of a class and of a function template (`templ::decl_maps`),
// with no `_Atomic` or address space in the unit. `DefClean` is not
// refused.
template <class T> using U = __typeof_unqual__(T);
template <class T, class D = U<T>> struct DefDep { using type = D; };
template <class T, class D = U<T>> void fn_def(T);
template <class T, class D = T> struct DefClean {};
#ifdef PROOF
static_assert(__is_same(DefDep<const int>::type, int));
#endif
