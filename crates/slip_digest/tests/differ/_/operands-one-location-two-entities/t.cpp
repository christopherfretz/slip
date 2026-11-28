#include "side.h"
// WP-156 fix round 5 (the fifth review's r04): a mark meets a row only with the
// row's entity. The macro's names share its expansion's location: `g` is walked
// by the body's stream, `f` only in a bound no stream walks, and binds
// `f(int)` on side A and `f(char)` on side B.
int g(int);
int f(int);
int f(char);
#ifndef B
#define BOTH g(0) + sizeof(char[sizeof(f(0))])
#else
#define BOTH g(0) + sizeof(char[sizeof(f('a'))])
#endif
int u() { return BOTH; }
