#include "dep/dep.h"
namespace legacy { int f() { return 0; } static int e() { return 4; } }
int main() { return legacy::e(); }
