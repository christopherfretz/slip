#include "dep/dep.h"
namespace legacy { extern "C" int w(int a) { return a; } inline bool same(int (*f)(int)) { return f == &w; } }
int main() { return legacy::same(legacy::p()) ? legacy::m() : 9; }
