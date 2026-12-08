#include "../head.h"
// WP-347: a declarator Kiln WP-4477 still misses (Kiln's
// `fail_closed_hole_after_outer_event` cell), as a class member.
template <class T> struct CD { void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X);
#ifdef PROOF
  static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
};
CD<n::S> x;
