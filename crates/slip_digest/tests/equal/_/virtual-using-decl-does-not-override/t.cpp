#include "side.h"
// WP-207: a using-declaration does not override a base virtual function
// ([class.virtual]/2). Under a valid rename of `Helper` -> `Helper2`, neither
// `D` nor `DT<Helper>` lists a virtual override for `using ...::f;`, and both
// sides remain equal.
struct I { virtual int f() const { return 1; } };
#ifndef B
struct Helper { int f() const { return 2; } };
struct D : I, Helper { using Helper::f; };
#else
struct Helper2 { int f() const { return 2; } };
struct D : I, Helper2 { using Helper2::f; };
#endif
template <class T> struct DT : I, T { using T::f; };
#ifndef B
DT<Helper> dt{};
#else
DT<Helper2> dt{};
#endif
