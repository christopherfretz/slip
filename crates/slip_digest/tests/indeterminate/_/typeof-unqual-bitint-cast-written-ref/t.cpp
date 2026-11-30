#include "side.h"
// WP-106 FR2 (WA1 / Kiln WP-3735 + WP-3736): caller_g keys g's canonical DependentBitInt parameter (keys ignore spelling/bit-int and expr_profile ignores DeclRefExpr.qualifier); killed exclusively by profile_lost_sugar in expr_dep::profile.
template <class X> struct Box { static constexpr int v = 0; };
Box<_Atomic int> *clean_box;
template <class T> void g(_BitInt(8 + Box<__typeof_unqual__(_Atomic int)>::v + sizeof(T)));
template <class T> void caller_g() { g<T>(0); }
