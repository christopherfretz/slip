#include "side.h"
// §9.5 PatternMemInit `pack_expansion` (and WP-214's `B(args)...` vs `B(args)`): `Bo<Ts>(1)...` (one initializer per element) vs `Bv<Ts...>(1)` (one initializer, the pack expanded in the id). In valid code the flag is fixed by the id and arguments (an unexpanded pack must be expanded, [temp.variadic]/5, and `...` over none is ill-formed), so it never differs alone.
template<class U> struct Bo { Bo(); Bo(int); };
template<class... Us> struct Bv { Bv(); Bv(int); };
#ifdef B
template<class... Ts> struct V : Bo<Ts>..., Bv<Ts...> { V() : Bv<Ts...>(1) {} };
#else
template<class... Ts> struct V : Bo<Ts>..., Bv<Ts...> { V() : Bo<Ts>(1)... {} };
#endif
