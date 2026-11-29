#include "side.h"
// WP-207 adversarial variant (base-class order): swapping base classes `M1, M2`
// vs `M2, M1` changes `D` (via `bases` order, ABI layout), while `D::f` overrides
// the same sorted set `{M1::f, M2::f}` on both sides (so `D::f` itself stays equal).
struct M1 { virtual int f() const { return 1; } };
struct M2 { virtual int f() const { return 2; } };
#ifndef B
struct D : M1, M2 { int f() const override { return 3; } };
#else
struct D : M2, M1 { int f() const override { return 3; } };
#endif
