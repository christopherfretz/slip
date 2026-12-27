#include "plain-inline-initializer.h"
namespace legacy { struct E { int v; }; }
struct S { int h = N<1>::m; };
int k = Def<Tag>::v;
int main() { return 7 + 43 * k; }
