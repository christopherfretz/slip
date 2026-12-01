#include "side.h"
// WP-230: a block-scope `extern` inside a member function of a class inside
// `extern "C"` has C language linkage as in clang 19 (`U cv`), so moving the
// class from namespace `a` to `b` keeps `cv` under `c_linkage` (unchanged:
// not added/removed).
#ifndef B
namespace a {
extern "C" {
struct S {
    int m() { extern int cv; return cv; }
};
}
}
#else
namespace b {
extern "C" {
struct S {
    int m() { extern int cv; return cv; }
};
}
}
#endif
