#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return DEPK(); } extern template struct Q<DEPK()>; }
int g();
int main() { return legacy::Q<4>().v(); }
