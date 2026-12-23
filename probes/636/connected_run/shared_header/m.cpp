#include "h.h"
#include "k.h"
namespace legacy { int z() { return 0; } }
int main() { return legacy::f() + legacy::k() - 7; }
