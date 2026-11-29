#include "side.h"
// WP-207: covariant return override in an instantiated class template under a
// valid rename of the base return type (`RBase` -> `RBase2`): mapped keys keep
// both the member key and its override key equal.
#ifndef B
struct RBase { int a; };
struct RDer : RBase { int b; };
struct I { virtual RBase *f() const { return nullptr; } };
#else
struct RBase2 { int a; };
struct RDer : RBase2 { int b; };
struct I { virtual RBase2 *f() const { return nullptr; } };
#endif
template <class T> struct D : I { T *f() const override { return nullptr; } };
D<RDer> d{};
