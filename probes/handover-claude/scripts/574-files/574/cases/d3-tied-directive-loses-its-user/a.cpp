#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return 0; } using namespace ext; }
// apart
// apart
namespace legacy { using namespace ext; }
// apart
// apart
namespace legacy { int user() { return k(0); } }
int main() { return legacy::user(); }
