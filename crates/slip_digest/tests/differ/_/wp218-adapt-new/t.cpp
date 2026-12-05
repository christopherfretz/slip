#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q4 build adaptations): side B adds f(long), which the call
// f(1L) written in a new's constrained placeholder binds instead of f(int); the value is
// the same, so only the binding changes (clang 19).
constexpr int f(int) { return 8; }
#ifdef B
constexpr int f(long) { return 8; }
#endif
template <class T, int N> concept C = sizeof(T) <= N;
int *u() { return new C<f(1L)> auto(0); }
