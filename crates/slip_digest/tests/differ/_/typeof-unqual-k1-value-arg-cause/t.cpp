#include "side.h"
// WP-106 fix round 3: K1 in an argument Kiln never converted, which a
// canonical argument list keeps as written (`ArgView::Expr`): the scan
// reads it though the list is canonical (clang: `X<true>`; Kiln: `X<false>`).
template <bool> struct X {};
#ifdef B
template <> struct X<__is_same(__typeof_unqual__(_Atomic int), int)> { int a; };
long m;
#else
template <> struct X<__is_same(__typeof_unqual__(_Atomic int), int)> { int a; };
int m;
#endif
