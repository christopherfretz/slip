#include "dep/dep.h"
extern "C" inline int c(int v) { return v; }
namespace legacy { int g() { return c(7); } }
int main() { return legacy::g(); }
