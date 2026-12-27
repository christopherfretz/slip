#include "own/t.h"
namespace legacy { int f() { int x = pick(A{}, 1); return x; } }
int main() { return legacy::f(); }
