#include "dep/dep.h"
extern "C" int c(int v) { return v; }
namespace legacy { int g() { return c(); } }
int main() { return legacy::g(); }
