#include "side.h"
// WP-106 FR2 (SF3 / X09): template-template parameter specialisation TT<T> can instantiate to a cv-qualified type -> indeterminate.
template <template <class> class TT, class T> struct S { __typeof_unqual__(TT<T>) *m; };
