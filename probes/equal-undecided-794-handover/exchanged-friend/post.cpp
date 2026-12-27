#include "plain-inline-initializer.h"
namespace acme { struct E { int v; }; }
int k = Def<Tag>::v;
struct S { int h = N<1>::m; };
int main() { return 7 + 43 * k; }
