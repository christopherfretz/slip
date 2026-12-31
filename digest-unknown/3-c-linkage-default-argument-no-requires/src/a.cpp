#include "dep/dep.h"
namespace legacy { extern "C" int cf(int x, int y) { return x + y; } }
int main() { return legacy::cf(1, 3); }
