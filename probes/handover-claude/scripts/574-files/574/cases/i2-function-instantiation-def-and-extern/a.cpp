#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return DEPK(); } template int t<DEPK()>(); }
int g();
int main() { return g(); }
