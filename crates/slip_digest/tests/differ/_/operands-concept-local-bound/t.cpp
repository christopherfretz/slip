#include "side.h"
// WP-156 fix round 4 (ruling 2): the concept-id written alone in an array bound names `n::K` on side A and `::K` on side B; its entry is joined at its `ConceptSpecializationExpr` and, unmet, a site-9 entry.
template <class T> concept K = true;
template <class T> struct Wr { T m; };
namespace n {
#ifndef B
template <class T> concept K = true;
template <class T> struct Wr { T m; };
#endif
int fk() { char b[K<int> ? 4 : 4]; return sizeof(b); }
}
