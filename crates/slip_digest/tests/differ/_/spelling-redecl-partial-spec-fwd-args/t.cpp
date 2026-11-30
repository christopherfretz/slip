// std: c++20
#include "side.h"
// PR #61 FR1 (N-4, direct kill for M4): `long f(long)` moves from between the
// forward declaration and the definition (side A) to before the forward
// declaration (side B), so the defining declaration's `args_as_written` sees
// `{f(int), f(long)}` on both sides and ONLY the non-defining forward
// declaration's `args_as_written` changes (`own_spelling::collect_decl_spelling`
// `partial_spec_info` `args_as_written`).
char f(int);
#ifdef B
long f(long);
#endif
template <class T, int N> struct P;
template <class T> struct P<T*, sizeof(f(T()))>;
#ifndef B
long f(long);
#endif
template <class T> struct P<T*, sizeof(f(T()))> { int x; };
