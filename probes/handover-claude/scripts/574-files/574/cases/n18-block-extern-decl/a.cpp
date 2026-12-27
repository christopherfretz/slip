#include "dep/dep.h"
#include "h1.h"
namespace legacy { int e() { return DEPK(); } }
int main() { return legacy::g(); }
