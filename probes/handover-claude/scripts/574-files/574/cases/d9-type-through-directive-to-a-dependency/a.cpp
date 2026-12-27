#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return 0; } using namespace n1; }
// apart
// apart
namespace legacy { using namespace n1; }
// apart
// apart
namespace legacy { int user() { return sizeof(E); } }
int main() { return legacy::user(); }
