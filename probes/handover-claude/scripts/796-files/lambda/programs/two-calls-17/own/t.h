#pragma once
#include "dep/h.h"
namespace legacy {
struct A { char c; };
constexpr int pick(A, long) { return 1; }
inline int f() { int x = pick(A{}, 1); return x + pick(A{}, 1) - 1; }
}
