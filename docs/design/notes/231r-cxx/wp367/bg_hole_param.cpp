#include "../head.h"
// WP-367: an implicit guide whose constructor template writes `U::X` in a
// declarator Kiln WP-4477 still misses (the `hole_member` declarator, as a
// parameter). Kiln notes the miss on the guide's specialisation, which no
// unit decides, so `<order>` pays it. Since Kiln WP-4850 the guide's
// default template argument (`bg_gic2`) has its row instead.
template <class T> struct D { template <class U> D(T, U, void (*(*)(int (*[sizeof(VT(typename U::X) *)])(int)))(typename U::X) = nullptr) {} D(int, n::S) {} };
D d{1, n::S{}};
