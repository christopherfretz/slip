#include "side.h"
// WP-212: class-type NTTP holding a diamond-inheritance member pointer.
struct A { int x; };
struct B1 : A {};
struct B2 : A {};
struct D : B1, B2 {};
struct Box { int D::*p; };
template <Box b> int ei() { return 0; }
#ifdef B
template int ei<Box{static_cast<int D::*>(static_cast<int B2::*>(&A::x))}>();
#else
template int ei<Box{static_cast<int D::*>(static_cast<int B1::*>(&A::x))}>();
#endif
