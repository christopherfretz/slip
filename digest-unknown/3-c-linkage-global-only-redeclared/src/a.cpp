#include "dep/dep.h"
namespace legacy { extern "C" int abs(int); int g() { return abs(-4); } }
int main() { return legacy::g(); }
