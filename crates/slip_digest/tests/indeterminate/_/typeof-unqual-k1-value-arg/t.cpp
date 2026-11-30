#include "side.h"
// WP-106 fix round 3, a differ pair until fix round 4: K1 in an argument
// Kiln never converted, which a canonical argument list keeps as written
// (`ArgView::Expr`; clang: `X<true>`; Kiln: `X<false>`). Fix round 4 (MF)
// refuses every unit of a unit holding K1 sugar (`walk::refuse_k1_tu`).
template <bool> struct X {};
template <> struct X<__is_same(__typeof_unqual__(_Atomic int), int)> { int a; };
int m;
