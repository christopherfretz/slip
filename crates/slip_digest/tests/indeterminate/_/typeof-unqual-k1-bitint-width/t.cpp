#include "side.h"
// WP-106 fix round 4 (MF, re-check d's d01, d01b, e03 and d13): K1 in a
// `_BitInt` width, of which Kiln keeps only the folded value (K8). clang
// reads `_BitInt(9)` (`__typeof_unqual__(_Atomic int)` is `int`); Kiln
// reads `_BitInt(8)`, the same as `_BitInt(8)` written. Every unit is
// refused (`walk::refuse_k1_tu`), including what is not a declaration.
#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))
W v;
void f(W);
struct S { W m; };
template <class T> struct G { G(int); };
G(int) -> G<W>;
int ord;
#ifdef PROOF
static_assert(__is_same(decltype(v), _BitInt(9)));
static_assert(sizeof(S) == 2);
G g(0);
static_assert(__is_same(decltype(g), G<_BitInt(9)>));
#endif
