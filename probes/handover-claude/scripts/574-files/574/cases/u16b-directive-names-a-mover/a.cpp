#include "dep/dep.h"
namespace legacy { namespace in {} }
// apart
// apart
namespace legacy { int f() { return DEPK(); } using namespace in; }
int main() { return 0; }
