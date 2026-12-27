#include "dep/dep.h"
int g();
namespace legacy { int e() { return DEPK(); } }
int main() { return g(); }
