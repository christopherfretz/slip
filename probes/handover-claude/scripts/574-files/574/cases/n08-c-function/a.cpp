#include "dep/dep.h"
#include "h1.h"
namespace legacy { extern "C" int e() { return DEPK(); } }
int main() { return g(); }
