#include "dep/dep.h"
namespace legacy { extern "C" { int v = 3; } inline bool same(int *f) { return f == &v; } }
int main() { return legacy::same(legacy::p()) ? legacy::m() : 9; }
