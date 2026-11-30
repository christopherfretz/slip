#include "side.h"
// WP-212: diamond-inheritance member pointer with distinct conversion paths.
struct A { int x; };
struct B1 : A {};
struct B2 : A {};
struct D : B1, B2 {};
template <int D::*p> int ei() { return 0; }
#ifdef B
template int ei<static_cast<int D::*>(static_cast<int B2::*>(&A::x))>();
#else
template int ei<static_cast<int D::*>(static_cast<int B1::*>(&A::x))>();
#endif
