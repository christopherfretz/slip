#include "side.h"
// WP-191 fix round 5 N-e1: a user-written deduction guide template for `G`
// and the guide Kiln (as clang) synthesizes from it for the alias
// template `GA` have the same template head, parameters and return type;
// the key of a deduction guide template names the template it deduces
// (`spec/digest-kinds.md` §3.3, `function_template`), so the two are
// distinct units and no `collision` refuses them. Side B spaces the same
// declarations differently.
template <class T> struct G { G(T); template <class U> G(U *); };
template <class U> G(U *) -> G<long>;
template <class T> using GA = G<T>;
#ifdef B
GA  v1( ( int * ) nullptr );
G  v2( ( int * ) nullptr );
#else
GA v1((int *)nullptr);
G v2((int *)nullptr);
#endif
#ifdef PROOF
static_assert(__is_same(decltype(v1), G<long>));
static_assert(__is_same(decltype(v2), G<long>));
#endif
