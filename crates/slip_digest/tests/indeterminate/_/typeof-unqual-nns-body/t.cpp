#include "side.h"
// WP-106 FR2 (SF2 / X11): write_canonical_nns lost_sugar_nns_cause scan on DependentScopeDeclRefExpr Box<U<T>>::v while f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> struct Box { static constexpr int v = 0; };
template <class T> int f(T) { return Box<T>::v; }
template <class T> int g(T) { return Box<U<T>>::v; }
