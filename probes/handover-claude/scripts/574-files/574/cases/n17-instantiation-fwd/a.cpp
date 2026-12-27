#include "dep/dep.h"
#include "h1.h"
namespace legacy { template <> int t<4>() { return DEPK(); } }
int main() { return legacy::g(); }
