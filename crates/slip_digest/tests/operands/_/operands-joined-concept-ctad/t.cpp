#include "side.h"
// WP-156 fix round 4 (ruling 2; mutations m08, m09): a concept-id and a
// class template named for deduction in a function body, which the
// stream walks. Their entries are joined at the `ConceptSpecializationExpr`
// and at the functional cast the body's walk marks, so neither is a
// site-9 entry. Unmarked, each would be unmet and written on both sides
// (the same answer, one entry more): only the counters show it.
template <class T> concept K = true;
template <class T> struct Wr { T m; };
int f() { return K<int> ? 1 : 2; }
int g() { return sizeof(Wr{1}); }
