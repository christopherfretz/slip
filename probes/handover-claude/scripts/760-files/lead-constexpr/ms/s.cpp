#include "own.h"
constexpr auto l = [](auto a) { return name_of(a); };
inline int f() { return l(legacy::R{}); }
int g = f();
#include "hook.h"
int main() { return g; }
