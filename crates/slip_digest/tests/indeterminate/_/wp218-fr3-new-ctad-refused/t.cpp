#include "side.h"
// std: c++20
// WP-218 re-check c, WA-1 (ledger row 79): side A of
// `differ/_/wp218-fr3-new-ctad-wa`. Kiln records the pattern's dependent
// `new H2(t)` with an allocated type whose class template argument
// deduction placeholder has `deduced` `None` (it should be dependent), so
// the call around it is bound at the definition, where clang binds it at
// the instantiation. The digest refuses the whole TU
// (`walk::refuse_var_ctad_tu`, cause `kiln/new-ctad-undeduced`) until Kiln
// records it as dependent.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
long pick(const void *);
template <class T> auto f(T t) { return pick(new H2(t)); }
auto use = f(1);
