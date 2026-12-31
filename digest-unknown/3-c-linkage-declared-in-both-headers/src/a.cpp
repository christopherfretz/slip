#include "dep/dep.h"
extern "C" int cf(int x) { return x; }
namespace legacy { int g() { return 0; } }
int main() { return legacy::cf(4); }
