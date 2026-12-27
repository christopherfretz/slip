#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return 0; } extern template struct ::G<4>; }
int main() { return G<4>().v(); }
