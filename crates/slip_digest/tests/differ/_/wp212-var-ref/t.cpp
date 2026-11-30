#include "side.h"
// WP-212: object reference NTTP shadowed in derived class: Base::x vs D::x.
struct Base { static int x; };
struct D : Base {
#ifdef B
    static int x;
#endif
};
template <int& r> int ei() { return 0; }
template int ei<D::x>();
