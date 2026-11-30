#include "side.h"
// WP-106 FR2 (SF2 / X04): v<_Atomic int> is instantiated cleanly first; non-dependent DeclRefExpr template_args inside decltype (canonical type const int) kills r.template_args scan mutant while f and v stay determinate.
template <class X> constexpr int v = 0;
constexpr int k = v<_Atomic int>;
auto f() -> decltype(v<_Atomic int>);
auto g() -> decltype(v<__typeof_unqual__(_Atomic int)>);
