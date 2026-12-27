#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return DEPK(); } using namespace n1; }
// apart
// apart
namespace legacy { using namespace n1; }
// apart
// apart
namespace legacy { int user() { return k(0); } }
int main() { return legacy::user(); }
