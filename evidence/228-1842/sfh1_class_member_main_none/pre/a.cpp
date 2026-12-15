#include "x.h"
namespace legacy {
struct Y { int v; };
struct W { struct { int as; }; union { int bs; }; };
inline int ua() { return W{}.as + W{}.bs; }
struct Z { int v; };
}
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + legacy::ua(); }
int main() { return 0; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
