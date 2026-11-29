#include "side.h"
// WP-156 fix round 4 (ruling 2): the class template named for deduction written alone in an array bound names `n::Wr` on side A and `::Wr` on side B; its entry is joined at its functional cast and, unmet, a site-9 entry.
template <class T> concept K = true;
template <class T> struct Wr { T m; };
namespace n {
#ifndef B
template <class T> concept K = true;
template <class T> struct Wr { T m; };
#endif
int tb[sizeof(Wr{1})];
}
