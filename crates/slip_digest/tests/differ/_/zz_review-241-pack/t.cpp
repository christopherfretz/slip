#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class... T> void fv(T...) {}
template <class... U> struct FP { friend void fv<>(int (*)[sizeof(X)], U...); };
FP<int, char> fp;
}
