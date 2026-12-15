#include "x.h"
namespace acme {
struct Y { int v; };
struct W { struct { int as; }; union { int bs; }; };
inline int ua() { return W{}.as + W{}.bs; }
} namespace legacy { struct Z { int v; }; } namespace acme {
}
int f(acme::Y &y, legacy::Z &z) { return y.v + z.v + acme::ua(); }
int main() { return 0; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
