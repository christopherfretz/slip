// std: c++20
#include "side.h"
// PR #61 FR1 (N-4, direct kill for M4): `long f(long)` moves from between the
// forward declaration and the definition (side A) to before the forward
// declaration (side B), so the defining declaration's `requires`-clause sees
// `{f(int), f(long)}` on both sides and ONLY the non-defining forward
// declaration's `requires`-clause changes (`own_spelling::collect_decl_spelling`
// `partial_spec_info` `walk_head`).
char f(int);
#ifdef B
long f(long);
#endif
template <class T> struct P { static constexpr int v = 0; };
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifndef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
int use() { return P<long*>::v; }
