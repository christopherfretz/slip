#include "side.h"
// WP-230: `__attribute__((internal_linkage))` in `extern "C"` gives internal
// linkage as in clang 19 (`_ZN1aL1fEv`, `_ZN1bL1fEv`), so moving it from
// namespace `a` to `b` removes `a::f()` and adds `b::f()` rather than keeping
// one `c_linkage` key.
#ifndef B
namespace a { extern "C" { __attribute__((internal_linkage)) void f() {} } }
#else
namespace b { extern "C" { __attribute__((internal_linkage)) void f() {} } }
#endif
