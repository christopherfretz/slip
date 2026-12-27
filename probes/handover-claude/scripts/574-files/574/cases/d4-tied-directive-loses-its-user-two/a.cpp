#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return 0; } using namespace ext; }
namespace legacy { int user(); }
int main() { return legacy::user(); }
