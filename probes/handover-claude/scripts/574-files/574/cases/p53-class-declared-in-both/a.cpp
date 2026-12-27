#include "dep/dep.h"
namespace legacy { int f() { return 0; } struct C { int m(); }; }
int main() { return legacy::C().m(); }
