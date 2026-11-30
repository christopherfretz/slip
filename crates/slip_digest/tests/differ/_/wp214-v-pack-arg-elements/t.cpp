#include "side.h"
// WP-214 variant: the pack in the arguments only, its pattern changed: `W(f(t)...)` vs `W(t...)`.
template<class T> T f(T);
struct W { template<class... Us> W(Us...); };
#ifdef B
template<class... Ts> struct V : W { V(Ts... t) : W(f(t)...) {} };
#else
template<class... Ts> struct V : W { V(Ts... t) : W(t...) {} };
#endif
