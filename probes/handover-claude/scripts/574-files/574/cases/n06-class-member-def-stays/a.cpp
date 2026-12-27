#include "dep/dep.h"
#include "h1.h"
namespace legacy { int C::m() { return DEPK(); } }
int main() { return legacy::g(); }
