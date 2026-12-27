#include "dep.h"
namespace mason { inline int f() { return 0; } }
inline int k(int) { return 7; }
struct S { decltype([] { using namespace mason; return k('a'); }) m; };
int g() { return S().m(); }
int main() { return g() + mason::f(); }
