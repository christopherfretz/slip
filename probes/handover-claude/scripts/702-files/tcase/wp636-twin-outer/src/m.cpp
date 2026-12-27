inline int k() { return 5; }
#include "dep/dep.h"
namespace legacy { inline int k() { return 1; } }
namespace legacy { int f() { return SIZE(); } }
int main() { return legacy::f(); }
