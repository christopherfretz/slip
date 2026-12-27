#include "dep/dep.h"
namespace legacy { inline int pick(int) { return 1; } }
namespace legacy { int f() { return SIZE(); } }
int main() { return legacy::f(); }
