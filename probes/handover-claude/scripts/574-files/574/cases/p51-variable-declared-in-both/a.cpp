#include "dep/dep.h"
namespace legacy { int f() { return 0; } extern int e; }
int main() { return legacy::e; }
