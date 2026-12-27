#include "dep/dep.h"
namespace legacy { int f() { return 0; } extern "C" int e(); }
int main() { return legacy::e(); }
