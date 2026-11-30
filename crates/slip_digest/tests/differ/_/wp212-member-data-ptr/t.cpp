#include "side.h"
// WP-212: pointer to data member shadowed in derived class: &Base::x vs &D::x.
struct Base { int x; };
struct D : Base {
#ifdef B
    int x;
#endif
};
template <auto p> int ei() { return 0; }
template int ei<&D::x>();
