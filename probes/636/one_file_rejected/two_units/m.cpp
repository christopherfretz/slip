#include "k.h"
namespace legacy { int f(); int z() { return 0; } }
int main() { return legacy::f() + legacy::k() + legacy::z(); }
