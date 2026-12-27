#include "dep/dep.h"
namespace legacy { struct C { int m(); int a[DEPK()]; }; int C::m() { return 4; } }
int main() { return legacy::C().m(); }
