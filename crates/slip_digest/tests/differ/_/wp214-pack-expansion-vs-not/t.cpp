#include "side.h"
// WP-214: `Bo<Ts>(1)...` and `Bv<Ts...>(1)` both written (A) vs the expansion dropped for a plain base `P(1)` (B): the flag, the id and the count of initializers of each kind change.
template<class U> struct Bo { Bo(); Bo(int); };
template<class... Us> struct Bv { Bv(); Bv(int); };
struct P { P(); P(int); };
#ifdef B
template<class... Ts> struct V : Bo<Ts>..., Bv<Ts...>, P { V() : P(1), Bv<Ts...>(2) {} };
#else
template<class... Ts> struct V : Bo<Ts>..., Bv<Ts...>, P { V() : Bo<Ts>(1)..., Bv<Ts...>(2) {} };
#endif
V<int, long> v;
