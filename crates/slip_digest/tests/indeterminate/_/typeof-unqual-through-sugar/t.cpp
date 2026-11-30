#include "side.h"
// WP-106 FR1 (R05): lost_sugar_cause scans through Typedef (S::a), Using (S::D::b), and Decltype (S::c).
template <class T> struct S {
    typedef __typeof_unqual__(T) Td;
    struct Inner { typedef __typeof_unqual__(T) K; };
    struct D : Inner { using Inner::K; K b; };
    Td a;
    __typeof_unqual__(T) x;
    decltype(x) c;
    T plain;
};
