#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q4 build adaptations): side B adds f(long), which the call
// f(1L) written in a vector_size argument binds instead of f(int); the value is
// the same, so only the binding changes (clang 19).
constexpr int f(int) { return 8; }
#ifdef B
constexpr int f(long) { return 8; }
#endif
typedef int v4 __attribute__((vector_size(f(1L) * 2)));
v4 v;
