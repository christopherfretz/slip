#include "dep/dep.h"
extern "C" int c(int v) { return v; }
namespace legacy {
template <int (*F)(int)> struct A { static constexpr int v = 1; };
template <> struct A<&::c> { static constexpr int v = 2; };
int g() { return A<&c>::v; }
}
int main() { return legacy::g(); }
