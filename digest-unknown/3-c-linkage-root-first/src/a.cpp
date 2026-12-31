namespace legacy { extern "C" int cf(int); }
#include "dep/dep.h"
namespace legacy { int g() { return cf(4); } }
extern "C" int cf(int x) { return x; }
int main() { return legacy::g(); }
