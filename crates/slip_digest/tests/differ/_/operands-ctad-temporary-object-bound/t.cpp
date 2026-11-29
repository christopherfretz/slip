#include "side.h"
// WP-156 fix round 5 (the fifth review's r12, its probe e09): a class template
// named for argument deduction by a temporary object (`Wr(1, 2)`, a
// `CXXTemporaryObjectExpr`) alone in a bound is joined (fix round 4, ruling 2):
// it finds `n::Wr` on side A and the global `Wr` on side B.
template <class T> struct Wr { Wr(T, T); T m; };
namespace n {
#ifndef B
template <class T> struct Wr { Wr(T, T); T m; };
#endif
int tb[sizeof(Wr(1, 2))];
}
