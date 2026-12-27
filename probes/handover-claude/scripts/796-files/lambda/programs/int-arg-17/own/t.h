#pragma once
#include "dep/h.h"
namespace legacy {
struct A { char c; };
constexpr int pick(char, long) { return 1; }
inline int f() { int x = pick('a', 1); return x; }
}
