#include "side.h"
#include "base.h"
// WP-207 adversarial variant (another file / #include): `Base`, `I` and the
// template `VS` live in `base.h`, while `n::S` and the instantiation `VS<n::S>`
// live in `t.cpp`.
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
VS<n::S> vs{};
int r = call(vs);
