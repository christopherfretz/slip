#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } template struct DQ<4>; }
int g();
int main() { return g(); }
