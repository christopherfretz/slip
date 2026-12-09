#include "../head.h"
// WP-367: `bg_hole_param` with `bg_gic2`'s default template argument. The
// implicit guide's specialisation has a row (the default, since Kiln
// WP-4850) and a miss (the parameter's declarator) at once.
template <class T> struct D { template <class U, class = VT(typename U::X)> D(T, U, void (*(*)(int (*[sizeof(VT(typename U::X) *)])(int)))(typename U::X) = nullptr) {} D(int, n::S) {} };
D d{1, n::S{}};
