#include "dep/dep.h"
extern "C" int c(int v) { return v; }
namespace legacy { inline constexpr int k = 7; int f() { return k; } }
namespace y { extern "C" int c(int = legacy::k); }
int main() { return y::c(); }
