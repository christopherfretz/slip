#include "x.h"
namespace acme {
} namespace legacy { struct Y { int v; }; } namespace acme {
struct W { struct { int as; }; union { int bs; }; };
inline int ua() { return W{}.as + W{}.bs; }
struct Z { int v; };
}
int f(legacy::Y &y, acme::Z &z) { return y.v + z.v + acme::ua(); }
int main() { return 0; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
